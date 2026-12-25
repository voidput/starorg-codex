# A full 1.13.0 profile

Written by the released 1.13.0 code (tag `v1.13.0`), not by hand: its own backend was asked to
change every setting on the fake install of `real_backend.rs`, then its folders were copied.
Everything is invented. `@BASE@` stands for the temporary folder, `PTU.` for the hash of the
channel's `USER.cfg` path, `Game.log.txt` for `Game.log`. The caches and locks are left out.
`as-1.13-reads-it.json` is what 1.13.0 itself answers about this profile.

`a_1_13_profile_keeps_everything_and_nothing_new_is_on` opens it with this version.

To check the way back with the real 1.13.0 as well, run that test with `UPDATE_OUT=<folder>`: it
copies what this version leaves there. Put it under a 1.13.0 checkout's fake install and compare its
answers with `as-1.13-reads-it.json` (done for 2.0.0 on 2026-12-24).
