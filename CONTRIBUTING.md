# Contributing

- `cargo build --release` and `cargo test --release` pass before every push.
- No GitHub Actions: xcyOS builds and tests locally or in a VM.
- Every bug fixed lands with a test that names it, and with a spectra rule or check that catches
  its shape (https://github.com/xcycx/spectra-rs). Run
  `spectra check --path . --no-clippy --kind defect`: no high findings.
- A finding that is not a bug gets a `// JUSTIFICATION: why` comment on or above its line.
- Keep upstream credit: new files from neri-greet or yami-greet keep their copyright in NOTICE.
