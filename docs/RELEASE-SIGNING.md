# Verifying and signing releases

A PCARA release can carry one signature over its `SHA256SUMS` file, which
covers every archive in the release. The signature is a hybrid of Ed25519 and
ML-DSA-65: both halves must verify, so it holds if either algorithm is broken,
including by a quantum computer. [ADR-0030](adr/ADR-0030-post-quantum-release-signing.md)
has the format.

> **No release and no release key have been published yet.** Until a key is
> listed in [`release-keys/trusted.txt`](../release-keys/trusted.txt), a release
> carries checksums only.

## Verifying a download

You need a `pcara` you already trust: one built from source
with `cargo install --path crates/pcara-cli --locked`, or an earlier release you
verified. An unverified binary cannot vouch for itself.

1. Download the archive for your platform, `SHA256SUMS` and
   `SHA256SUMS.sig.json` from the release page.
2. Get the release public key from this repository's
   `release-keys/trusted.txt`, and check that its key ID matches the one
   published on polyglot.guru and in the release notes.
3. Run:

   ```sh
   pcara release verify SHA256SUMS \
     --signature SHA256SUMS.sig.json \
     --trusted-keys release-keys/trusted.txt \
     --revoked-keys release-keys/revoked.txt \
     --tag v0.3.0 \
     --archive pcara-v0.3.0-x86_64-unknown-linux-gnu.tar.gz
   ```

   Use the tag and archive name you downloaded. `--revoked-keys` can be left
   out while `revoked.txt` lists no keys.

The command succeeds only when the signer is trusted and not revoked, both
halves verify, the signature is for that tag, and the archive matches its checksum.
Do not install anything it refuses.

## Signing a release

This part is for maintainers. Releases are signed offline: the private key
never goes to CI or GitHub, and the release workflow does not check the
signature.

### Create the key

On a computer you trust, preferably offline, with a `pcara` you trust:

```sh
pcara cryptosec keygen --private-key pcara-release.key --public-key pcara-release.pub
pcara cryptosec inspect-key --public-key pcara-release.pub
```

`keygen` writes a hybrid key by default, will not overwrite a file without
`--force`, and sets mode `0600` on Unix. On Windows it does not restrict the
file, so create it in an encrypted vault or a folder only you can open.
`inspect-key` prints the key ID.

Keep the private key in a password manager or encrypted vault, with an offline
backup stored separately. Never commit it, attach it to an issue or leave it
unencrypted in cloud storage.

To publish the public half, add it as one line in `release-keys/trusted.txt`
through a pull request, and publish the key ID on polyglot.guru and in each
release's notes.

### Sign and publish

1. Create the draft release as described in
   [development.md](development.md#releases).
2. Download `SHA256SUMS` from the draft. On the computer that holds the key:

   ```sh
   pcara release sign SHA256SUMS --tag v0.3.0 \
     --signing-key pcara-release.key --output SHA256SUMS.sig.json
   pcara release verify SHA256SUMS --signature SHA256SUMS.sig.json \
     --trusted-keys release-keys/trusted.txt --tag v0.3.0
   ```

3. Upload `SHA256SUMS.sig.json` to the draft, then publish it.

### Rotate the key

Create a new key and list its public half in `trusted.txt` beside the old one.
Sign the next release with the new key. Then remove the old key from
`trusted.txt`, or move it to `revoked.txt` if it may have been exposed.

### If the key may be compromised

Add its key ID to `release-keys/revoked.txt` at once and announce it wherever
the key was published. Create a new key and sign the current releases again.
