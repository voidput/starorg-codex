# Signed statement fixtures (plugin sandbox, task S5)

Made-up values only. No key here signs anything real, and no private key was ever written to
disk: the key pair was generated in memory by a throwaway program, used to sign the files below,
and dropped when it exited. Only the public half is kept.

Made on 2026-12-28 with a scratch Rust program outside this repository using the `minisign`
crate 0.11.0 (`KeyPair::generate_unencrypted_keypair(KeyAlgorithm::Ed25519)`, then
`minisign::sign` with the public key, the trusted comment
`timestamp:1766880000<TAB>file:<name>` and the untrusted comment
`signature from tauri secret key`), the minisign text wrapped once in standard base64, as
`tauri signer sign` does (see `../package-v1/README.md`). Prehashed (`ED`). No `version:` field:
a statement carries its own version-free content. Each `.json` ends with one newline.

| File | What |
|---|---|
| `statement-key.pub` | the plugin key that signs the statements (minisign `.pub` text) |
| `s1.json` + `.sig` | `com.example.lights`, counter 1, minimum 1.0.0, nothing lifted |
| `s2.json` + `.sig` | counter 2, minimum 1.3.0, lifts block 5 |
| `s2-other.json` + `.sig` | counter 2 again with other content (minimum 1.0.0, nothing lifted) |
| `wrong-kind.json` + `.sig` | a validly signed file whose `kind` is not the statement's |

To make new ones, write a new throwaway program the same way; never commit its secret key.
