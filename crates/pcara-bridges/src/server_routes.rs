//! HTTP routes registered in Rust (axum, actix-web, Rocket) and Go
//! (`net/http`, gorilla/mux, chi, gin, echo, fiber).
//!
//! Only paths written as string literals are read. A route whose method is not
//! stated keeps `None`, so it can only become a candidate link.

use std::collections::BTreeSet;
use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

use crate::code::{Code, Syntax};
use crate::http_python::join_paths;
use crate::{
    endpoint_record, line_range, symbol_for_line, EndpointRecord, SourceFile, SymbolLocation,
};

/// How many routers deep a path prefix is followed.
const MAX_NESTING: usize = 5;

struct Route {
    offset: usize,
    path: String,
    /// Empty when the method is not stated.
    methods: Vec<String>,
    handler: Option<String>,
}

fn records(
    source: &SourceFile<'_>,
    symbols: &[SymbolLocation<'_>],
    extractor: &str,
    routes: Vec<Route>,
) -> Vec<EndpointRecord> {
    let mut seen = BTreeSet::new();
    let mut records = Vec::new();
    for route in routes {
        let range = line_range(source.content, route.offset);
        let symbol_id = symbol_for_line(
            symbols,
            source.path,
            route.handler.as_deref().unwrap_or(""),
            range.start_line,
        );
        let methods: Vec<Option<String>> = if route.methods.is_empty() {
            vec![None]
        } else {
            route.methods.into_iter().map(Some).collect()
        };
        for method in methods {
            if !seen.insert((route.path.clone(), method.clone(), route.offset)) {
                continue;
            }
            let facts: Vec<(&str, &str)> = route
                .handler
                .iter()
                .map(|handler| ("handler", handler.as_str()))
                .collect();
            records.push(endpoint_record(
                source.path,
                "server",
                symbol_id.clone(),
                method,
                route.path.clone(),
                range.clone(),
                extractor,
                &facts,
            ));
        }
    }
    records
}

// ---------------------------------------------------------------- Rust

static RUST_ROUTE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\.\s*route\s*\(").expect("regex"));
static RUST_METHOD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(get|post|put|patch|delete|head|options|any|on)(?:_service)?\s*\(")
        .expect("regex")
});
static RUST_TO: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\.\s*to\s*\(\s*([A-Za-z_][\w:]*)\s*\)").expect("regex"));
static RUST_PATH: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*([A-Za-z_][\w:]*)\s*[,)]").expect("regex"));
static RUST_ATTRIBUTE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"#\[\s*(?:actix_web::|rocket::|web::)?(get|post|put|patch|delete|head|options)\s*\(",
    )
    .expect("regex")
});
static RUST_FN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bfn\s+([A-Za-z_]\w*)[^;{]*\{").expect("regex"));
static RUST_ASSIGNMENT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:[;{}]|^)\s*(?:let\s+(?:mut\s+)?)?([A-Za-z_]\w*)\s*(?::\s*[^=;{}]+)?=[^=]")
        .expect("regex")
});
static RUST_NEST: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\.\s*(nest|merge)\s*\(").expect("regex"));
static RUST_ROUTER_NAME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*((?:[A-Za-z_]\w*::)*)([A-Za-z_]\w*)\s*(\()?").expect("regex")
});
static RUST_TESTS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"#\[cfg\(test\)\]\s*(?:pub\s+)?mod\s+\w+\s*\{").expect("regex"));

/// A router placed under a path by `.nest("/api", router)`, or under none by
/// `.merge(router)`.
struct Nest {
    offset: usize,
    prefix: String,
    /// The argument, holding any routes written in place.
    argument: Range<usize>,
    /// Module path and name of the router, and whether it is a function call.
    router: Option<(String, String, bool)>,
}

struct RustFile<'s, 'a> {
    source: &'s SourceFile<'a>,
    code: Code<'a>,
    functions: Vec<(String, Range<usize>)>,
    /// Statements that give a variable its value.
    assignments: Vec<(String, Range<usize>)>,
    nests: Vec<Nest>,
}

pub(crate) fn extract_rust_routes(
    sources: &[SourceFile<'_>],
    symbols: &[SymbolLocation<'_>],
) -> Vec<EndpointRecord> {
    let files: Vec<RustFile<'_, '_>> = sources.iter().filter_map(rust_file).collect();
    let mut found = Vec::new();
    for (index, file) in files.iter().enumerate() {
        let mut routes = rust_attribute_routes(&file.code);
        for (offset, path, methods, handler) in rust_router_calls(&file.code) {
            for prefix in rust_prefixes(&files, index, offset, MAX_NESTING) {
                routes.push(Route {
                    offset,
                    path: join_paths(&[&prefix, &path]),
                    methods: methods.clone(),
                    handler: handler.clone(),
                });
            }
        }
        found.extend(records(file.source, symbols, "rust-http-route", routes));
    }
    found
}

fn rust_file<'s, 'a>(source: &'s SourceFile<'a>) -> Option<RustFile<'s, 'a>> {
    if !source.path.ends_with(".rs")
        || source.path.starts_with("tests/")
        || source.path.contains("/tests/")
    {
        return None;
    }
    let text = std::str::from_utf8(source.content).ok()?;
    if !["axum", "actix", "rocket", "Router"]
        .iter()
        .any(|name| text.contains(name))
    {
        return None;
    }
    let mut code = Code::new(text, Syntax::Rust);
    let tests: Vec<Range<usize>> = RUST_TESTS
        .find_iter(&code.masked)
        .filter_map(|found| Some(found.start()..code.matching(found.end() - 1)? + 1))
        .collect();
    for range in tests {
        let blank: String = code.masked[range.clone()]
            .chars()
            .map(|c| if c == '\n' { '\n' } else { ' ' })
            .collect();
        // Comments and strings are already spaces, but a name may not be ASCII.
        if blank.len() == range.len() {
            code.masked.replace_range(range, &blank);
        }
    }
    let functions = RUST_FN
        .captures_iter(&code.masked)
        .filter_map(|captures| {
            let open = captures.get(0)?.end() - 1;
            Some((captures[1].to_string(), open..code.matching(open)?))
        })
        .collect();
    let assignments = RUST_ASSIGNMENT
        .captures_iter(&code.masked)
        .filter_map(|captures| {
            let start = captures.get(0)?.end() - 1;
            Some((
                captures[1].to_string(),
                start..statement_end(&code.masked, start),
            ))
        })
        .collect();
    let nests = RUST_NEST
        .captures_iter(&code.masked)
        .filter_map(|captures| {
            let whole = captures.get(0)?;
            let close = code.matching(whole.end() - 1)?;
            let (prefix, start) = if &captures[1] == "nest" {
                let (path, after) = code.string_at(whole.end())?;
                (path.to_string(), code.argument_end(after, close) + 1)
            } else {
                (String::new(), whole.end())
            };
            let router = RUST_ROUTER_NAME
                .captures(code.masked.get(start..close)?)
                .map(|name| {
                    let module = name[1].trim_end_matches("::");
                    let module = module.rsplit("::").next().unwrap_or("").to_string();
                    (module, name[2].to_string(), name.get(3).is_some())
                });
            Some(Nest {
                offset: whole.start(),
                prefix,
                argument: start..close,
                router,
            })
        })
        .collect();
    Some(RustFile {
        source,
        code,
        functions,
        assignments,
        nests,
    })
}

fn statement_end(masked: &str, start: usize) -> usize {
    let mut depth = 0usize;
    for (index, byte) in masked.bytes().enumerate().skip(start) {
        match byte {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' if depth == 0 => return index,
            b')' | b']' | b'}' => depth -= 1,
            b';' if depth == 0 => return index,
            _ => {}
        }
    }
    masked.len()
}

/// The paths a router expression at `offset` is served under. Empty path when
/// it is not placed under another router.
fn rust_prefixes(
    files: &[RustFile<'_, '_>],
    index: usize,
    offset: usize,
    depth: usize,
) -> Vec<String> {
    let root = vec![String::new()];
    let Some(depth) = depth.checked_sub(1) else {
        return root;
    };
    let file = &files[index];
    let smallest = |ranges: &[(String, Range<usize>)]| {
        ranges
            .iter()
            .filter(|(_, range)| range.contains(&offset))
            .min_by_key(|(_, range)| range.len())
            .cloned()
    };
    let below = |index: usize, nest: &Nest| -> Vec<String> {
        rust_prefixes(files, index, nest.offset, depth)
            .iter()
            .map(|outer| join_paths(&[outer, &nest.prefix]))
            .collect()
    };
    if let Some(nest) = file
        .nests
        .iter()
        .filter(|nest| nest.argument.contains(&offset))
        .min_by_key(|nest| nest.argument.len())
    {
        return below(index, nest);
    }
    let function = smallest(&file.functions);
    if let Some((name, assigned)) = smallest(&file.assignments) {
        let scope = function
            .as_ref()
            .map_or(0..file.code.text.len(), |(_, range)| range.clone());
        // An assignment around a whole function says nothing about it.
        if scope.start <= assigned.start {
            let placed: Vec<String> = file
                .nests
                .iter()
                .filter(|nest| scope.contains(&nest.offset) && !assigned.contains(&nest.offset))
                .filter(|nest| {
                    nest.router.as_ref().is_some_and(|(module, router, call)| {
                        module.is_empty() && *router == name && !call
                    })
                })
                .flat_map(|nest| below(index, nest))
                .collect();
            if !placed.is_empty() {
                return unique(placed);
            }
        }
    }
    let Some((name, _)) = function else {
        return root;
    };
    let module = module_name(file.source.path);
    let placed: Vec<String> = files
        .iter()
        .enumerate()
        .flat_map(|(other, file)| file.nests.iter().map(move |nest| (other, nest)))
        .filter(|(other, nest)| {
            nest.router
                .as_ref()
                .is_some_and(|(qualifier, router, call)| {
                    *call
                        && *router == name
                        && if qualifier.is_empty() || qualifier == "self" {
                            *other == index || imports_from(&files[*other], module, &name)
                        } else {
                            qualifier == module
                        }
                })
        })
        .flat_map(|(other, nest)| below(other, nest))
        .collect();
    if placed.is_empty() {
        root
    } else {
        unique(placed)
    }
}

fn unique(mut values: Vec<String>) -> Vec<String> {
    values.sort();
    values.dedup();
    values
}

/// `users` for both `users.rs` and `users/mod.rs`.
fn module_name(path: &str) -> &str {
    let path = path.trim_end_matches(".rs").trim_end_matches("/mod");
    path.rsplit('/').next().unwrap_or(path)
}

/// Whether the file has a `use` of `name` from a module called `module`.
fn imports_from(file: &RustFile<'_, '_>, module: &str, name: &str) -> bool {
    file.code
        .masked
        .split(';')
        .filter_map(|statement| statement.trim_start().strip_prefix("use "))
        .any(|statement| {
            let mut words = statement.split(|c: char| !(c.is_alphanumeric() || c == '_'));
            words.any(|word| word == module) && words.any(|word| word == name)
        })
}

type RouterCall = (usize, String, Vec<String>, Option<String>);

fn rust_router_calls(code: &Code<'_>) -> Vec<RouterCall> {
    let mut found = Vec::new();
    for call in RUST_ROUTE.find_iter(&code.masked) {
        let Some(close) = code.matching(call.end() - 1) else {
            continue;
        };
        let Some((path, after)) = code.string_at(call.end()) else {
            continue;
        };
        if after >= close || !path.starts_with('/') {
            continue;
        }
        let start = code.argument_end(after, close);
        let argument = code.masked.get(start..close).unwrap_or("");
        let mut methods = Vec::new();
        let mut handler = None;
        let mut any = false;
        for captures in RUST_METHOD.captures_iter(argument) {
            let Some(whole) = captures.get(0) else {
                continue;
            };
            // Only the router itself, not calls inside a handler or a layer.
            let depth = argument[..whole.start()]
                .bytes()
                .fold(0i32, |depth, b| match b {
                    b'(' | b'{' | b'[' => depth + 1,
                    b')' | b'}' | b']' => depth - 1,
                    _ => depth,
                });
            if depth != 0 {
                continue;
            }
            match &captures[1] {
                "any" | "on" => any = true,
                method => methods.push(method.to_ascii_uppercase()),
            }
            if handler.is_none() {
                handler = RUST_PATH
                    .captures(argument.get(whole.end()..).unwrap_or(""))
                    .or_else(|| RUST_TO.captures(argument))
                    .map(|name| last_name(&name[1]));
            }
        }
        if any {
            methods.clear();
        }
        // A handler for two methods is two functions, and only one is known.
        if methods.len() > 1 {
            handler = None;
        }
        found.push((call.start(), path.to_string(), methods, handler));
    }
    found
}

fn last_name(path: &str) -> String {
    path.rsplit([':', '.']).next().unwrap_or(path).to_string()
}

/// `#[get("/users/{id}")]` above a handler, as in actix-web and Rocket.
fn rust_attribute_routes(code: &Code<'_>) -> Vec<Route> {
    RUST_ATTRIBUTE
        .captures_iter(&code.masked)
        .filter_map(|captures| {
            let whole = captures.get(0)?;
            let (path, after) = code.string_at(whole.end())?;
            if !path.starts_with('/') {
                return None;
            }
            let next = RUST_FN.captures(&code.masked[after..])?;
            Some(Route {
                offset: whole.start(),
                path: rocket_path(path),
                methods: vec![captures[1].to_ascii_uppercase()],
                handler: Some(next[1].to_string()),
            })
        })
        .collect()
}

/// Rocket writes `/users/<id>?<page>` for `/users/{id}`.
fn rocket_path(path: &str) -> String {
    let path = path.split('?').next().unwrap_or(path);
    path.replace('<', "{").replace('>', "}")
}

// ------------------------------------------------------------------ Go

static GO_ROUTE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b([A-Za-z_]\w*)\.([A-Z]\w*)\s*\(").expect("regex"));
static GO_GROUP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b([A-Za-z_]\w*)\s*:?=\s*([A-Za-z_]\w*)\.(?:Group|PathPrefix)\s*\(")
        .expect("regex")
});
static GO_BLOCK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\.Route\s*\(").expect("regex"));
static GO_HANDLER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*,\s*([A-Za-z_][\w.]*)\s*,?\s*\)").expect("regex"));
static GO_METHODS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\)\s*\.\s*Methods\s*\(").expect("regex"));
static GO_HTTP_METHOD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#""([A-Z]+)"|http\.Method([A-Z]\w*)"#).expect("regex"));

const GO_ROUTERS: [&str; 5] = [
    "github.com/go-chi/chi",
    "github.com/gin-gonic/gin",
    "github.com/labstack/echo",
    "github.com/gofiber/fiber",
    "github.com/gorilla/mux",
];

pub(crate) fn extract_go_routes(
    source: &SourceFile<'_>,
    symbols: &[SymbolLocation<'_>],
) -> Vec<EndpointRecord> {
    if source.path.ends_with("_test.go") {
        return Vec::new();
    }
    let Ok(text) = std::str::from_utf8(source.content) else {
        return Vec::new();
    };
    let has_router = GO_ROUTERS.iter().any(|router| text.contains(router));
    if !has_router && !text.contains("\"net/http\"") {
        return Vec::new();
    }
    let code = Code::new(text, Syntax::Go);
    let mut routes = Vec::new();
    for captures in GO_ROUTE.captures_iter(&code.masked) {
        let (Some(whole), Some(object)) = (captures.get(0), captures.get(1)) else {
            continue;
        };
        let function = &captures[2];
        let method = match function {
            "HandleFunc" | "Handle" => None,
            "Any" | "All" if has_router => None,
            _ if has_router && is_http_method(function) => Some(function.to_ascii_uppercase()),
            _ => continue,
        };
        let Some(close) = code.matching(whole.end() - 1) else {
            continue;
        };
        let Some((pattern, after)) = code.string_at(whole.end()) else {
            continue;
        };
        // A route has a handler; a request such as `client.Get("/x")` has none.
        if code.masked[after..close].trim().is_empty() {
            continue;
        }
        let (stated, path) = go_pattern(pattern);
        if !path.starts_with('/') && !(path.is_empty() && has_router) {
            continue;
        }
        let mut methods: Vec<String> = method.or(stated).into_iter().collect();
        if let Some(found) = GO_METHODS.find(&code.masked[close..]) {
            let open = close + found.end() - 1;
            let arguments = code
                .matching(open)
                .and_then(|end| code.text.get(open..end))
                .unwrap_or("");
            methods.extend(GO_HTTP_METHOD.captures_iter(arguments).filter_map(|name| {
                let name = name.get(1).or_else(|| name.get(2))?;
                Some(name.as_str().to_ascii_uppercase())
            }));
        }
        let prefix = go_prefix(&code, object.as_str(), whole.start(), MAX_NESTING);
        routes.push(Route {
            offset: whole.start(),
            path: join_paths(&[&prefix, path]),
            methods,
            handler: GO_HANDLER
                .captures(&code.masked[after..=close])
                .map(|name| last_name(&name[1])),
        });
    }
    records(source, symbols, "go-http-route", routes)
}

fn is_http_method(name: &str) -> bool {
    matches!(
        name.to_ascii_uppercase().as_str(),
        "GET" | "POST" | "PUT" | "PATCH" | "DELETE" | "HEAD" | "OPTIONS"
    )
}

/// Split a `net/http` pattern, `[METHOD ][HOST]/PATH`.
fn go_pattern(pattern: &str) -> (Option<String>, &str) {
    let (method, rest) = match pattern.split_once([' ', '\t']) {
        Some((method, rest)) if is_http_method(method) => {
            (Some(method.to_string()), rest.trim_start())
        }
        _ => (None, pattern),
    };
    let path = rest.find('/').map_or(rest, |start| &rest[start..]);
    (method, path.trim_end_matches("{$}"))
}

/// The path of the group a router variable stands for at `offset`.
fn go_prefix(code: &Code<'_>, object: &str, offset: usize, depth: usize) -> String {
    let Some(depth) = depth.checked_sub(1) else {
        return String::new();
    };
    // The start of the enclosing top-level function.
    let scope = code.masked[..offset].rfind("\nfunc ").unwrap_or(0);
    let group = GO_GROUP
        .captures_iter(&code.masked[scope..offset])
        .filter(|captures| &captures[1] == object && &captures[2] != object)
        .last();
    if let Some(captures) = group {
        let (Some(whole), Some(parent)) = (captures.get(0), captures.get(2)) else {
            return String::new();
        };
        let path = code
            .string_at(scope + whole.end())
            .map_or("", |(path, _)| path);
        let outer = go_prefix(code, parent.as_str(), scope + whole.start(), depth);
        return join_paths(&[&outer, path]);
    }
    // chi: `r.Route("/api", func(r chi.Router) { ... })`.
    let blocks: Vec<&str> = GO_BLOCK
        .find_iter(&code.masked[scope..offset])
        .filter(|found| {
            code.matching(scope + found.end() - 1)
                .is_some_and(|close| close > offset)
        })
        .filter_map(|found| code.string_at(scope + found.end()).map(|(path, _)| path))
        .collect();
    join_paths(&blocks)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    fn found(files: &[(&str, &str)]) -> BTreeMap<String, String> {
        let sources: Vec<SourceFile<'_>> = files
            .iter()
            .map(|(path, text)| SourceFile {
                path,
                content: text.as_bytes(),
            })
            .collect();
        let mut records = extract_rust_routes(&sources, &[]);
        for source in sources.iter().filter(|source| source.path.ends_with(".go")) {
            records.extend(extract_go_routes(source, &[]));
        }
        records
            .into_iter()
            .map(|record| {
                let method = record.endpoint.method.unwrap_or_else(|| "?".to_string());
                let handler = record.evidence.facts.get("handler").cloned();
                (
                    format!("{method} {}", record.endpoint.target),
                    handler.unwrap_or_default(),
                )
            })
            .collect()
    }

    fn expect(files: &[(&str, &str)], routes: &[(&str, &str)]) {
        let routes: BTreeMap<String, String> = routes
            .iter()
            .map(|(route, handler)| (route.to_string(), handler.to_string()))
            .collect();
        assert_eq!(found(files), routes);
    }

    #[test]
    fn reads_axum_routes_over_several_lines() {
        expect(
            &[(
                "src/http.rs",
                "use axum::Router;\nfn app() -> Router {\n  Router::new()\n\
                 .route(\"/v1/blocks/{height}\", get(api::get_block))\n\
                 .route(\n  \"/v1/items\",\n  get(list).post(create).layer(get(nope)),\n)\n\
                 .route(\"/any\", any(all)) // .route(\"/off\", get(off))\n\
                 .route(PATH, get(constant))\n}\n\
                 #[cfg(test)]\nmod tests { fn t() { Router::new().route(\"/t\", get(t)); } }\n",
            )],
            &[
                ("GET /v1/blocks/{height}", "get_block"),
                ("GET /v1/items", ""),
                ("POST /v1/items", ""),
                ("? /any", "all"),
            ],
        );
    }

    #[test]
    fn follows_nested_axum_routers() {
        expect(
            &[
                (
                    "src/main.rs",
                    "use axum::Router;\nmod users;\nfn app() -> Router {\n\
                     let admin = Router::new().route(\"/stats\", get(stats));\n\
                     let v1 = Router::new().nest(\"/users\", users::routes()).merge(extra());\n\
                     Router::new().nest(\"/v1\", v1).nest(\"/admin\", admin)\n\
                     .nest(\"/in\", Router::new().route(\"/place\", get(place)))\n\
                     .route(\"/health\", get(health))\n}\n\
                     fn extra() -> Router { Router::new().route(\"/extra\", get(more)) }\n",
                ),
                (
                    "src/users.rs",
                    "use axum::Router;\npub fn routes() -> Router {\n\
                     Router::new().route(\"/\", get(list)).route(\"/{id}\", get(one))\n}\n",
                ),
            ],
            &[
                ("GET /admin/stats", "stats"),
                ("GET /v1/users/", "list"),
                ("GET /v1/users/{id}", "one"),
                ("GET /v1/extra", "more"),
                ("GET /in/place", "place"),
                ("GET /health", "health"),
            ],
        );
    }

    #[test]
    fn reads_actix_and_rocket_attributes() {
        expect(
            &[(
                "src/main.rs",
                "use actix_web::get;\n#[get(\"/users/{id}\")]\nasync fn user() -> String { x }\n\
                 #[rocket::post(\"/posts/<id>?<page>\", data = \"<body>\")]\nfn post() { }\n\
                 fn app() { App::new().route(\"/hi\", web::get().to(hi)); }\n",
            )],
            &[
                ("GET /users/{id}", "user"),
                ("POST /posts/{id}", "post"),
                ("GET /hi", "hi"),
            ],
        );
    }

    #[test]
    fn reads_go_standard_library_patterns() {
        let text = "package api\nimport \"net/http\"\nfunc (s *S) routes(mux *http.ServeMux) {\n\
                    mux.HandleFunc(\"GET /api/models/{id}\", s.handleModel)\n\
                    mux.HandleFunc(\"/v1/models\", func(w http.ResponseWriter, r *http.Request) {})\n\
                    mux.Handle(\"POST example.com/x/{$}\", wrap(s.x))\n\
                    // mux.HandleFunc(\"/off\", s.off)\n\
                    client.Get(\"/request\")\n}\n";
        expect(
            &[("api.go", text), ("api_test.go", text)],
            &[
                ("GET /api/models/{id}", "handleModel"),
                ("? /v1/models", ""),
                ("POST /x/", ""),
            ],
        );
    }

    #[test]
    fn reads_go_router_groups() {
        expect(
            &[
                (
                    "gin.go",
                    "import \"github.com/gin-gonic/gin\"\nfunc a(r *gin.Engine) {\n\
                     api := r.Group(\"/api\")\nv1 := api.Group(\"/v1\")\n\
                     v1.GET(\"/users/:id\", auth, h.user)\nr.POST(\"/login\", login)\n\
                     c.Get(\"/no-handler\")\n}\nfunc b(api *gin.Engine) { api.PUT(\"/b\", b) }\n",
                ),
                (
                    "chi.go",
                    "import \"github.com/go-chi/chi/v5\"\nfunc c(r chi.Router) {\n\
                     r.Route(\"/shop\", func(r chi.Router) {\n r.Delete(\"/{id}\", remove)\n})\n\
                     r.Get(\"/after\", after)\n}\n",
                ),
                (
                    "mux.go",
                    "import \"github.com/gorilla/mux\"\nfunc d(r *mux.Router) {\n\
                     s := r.PathPrefix(\"/m\").Subrouter()\n\
                     s.HandleFunc(\"/x\", x).Methods(\"GET\", http.MethodPost)\n}\n",
                ),
            ],
            &[
                ("GET /api/v1/users/:id", ""),
                ("POST /login", "login"),
                ("PUT /b", "b"),
                ("DELETE /shop/{id}", "remove"),
                ("GET /after", "after"),
                ("GET /m/x", "x"),
                ("POST /m/x", "x"),
            ],
        );
    }
}
