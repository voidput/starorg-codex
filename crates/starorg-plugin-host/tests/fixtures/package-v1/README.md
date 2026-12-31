# Package reader fixtures (plugin sandbox, task S4)

Made-up values only. No key here signs anything real, and no private key was ever written to
disk: the three key pairs were generated in memory by a throwaway program, used to sign the
files below, and dropped when it exited. Only the public halves are kept.

Made on 2026-12-28 with a scratch Rust program outside this repository (rustc 1.99.0) using the
`minisign` crate 0.11.0 (the library `tauri signer sign` uses), `ed25519-dalek` 2.2.0 (for the
legacy signature only) and `zip` 2.6.1. The `tauri` CLI was not installed on the machine, so the
program does what the CLI's `sign_file` does: `minisign::sign` with the public key, the trusted
comment and the untrusted comment `signature from tauri secret key`, then the whole minisign
signature text wrapped once in standard base64. The algorithm is the prehashed `ED`; the trusted
comment is `timestamp:1766880000<TAB>file:<package name><TAB>version:<v>`.

| File | What |
|---|---|
| `plugin-key.pub` | the plugin key (minisign `.pub` text) |
| `spare-key.pub` | a second plugin key that signs nothing (the offline spare's place) |
| `updater-key.pub` | stands in for the app updater's key |
| `com.example.lights-1.2.0.scplugin` | a valid package: id `com.example.lights`, version 1.2.0 |
| `com.example.lights-1.2.0.scplugin.sig` | its signature by the plugin key, `version:1.2.0` |
| `signed-1.3.0.sig` | the same package signed by the plugin key with `version:1.3.0` |
| `no-version.sig` | the same package signed by the plugin key, no `version:` field |
| `updater-key.sig` | the same package signed by the updater key, `version:1.2.0` |
| `legacy.sig` | the same package signed by the plugin key in legacy mode (algorithm `Ed`, not prehashed), `version:1.2.0`, same wrapping |

To make new ones, write a new throwaway program the same way; never commit its secret keys.
The hostile zips of the tests are built in the tests themselves.
