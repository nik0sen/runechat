# Contributing to RuneChat

Thank you for your interest in contributing to RuneChat!

## Licensing & Headers

RuneChat is licensed under the **MIT + No Capture License (`MITNC-1.1`)** — see [`LICENSE`](LICENSE) for details.

- By submitting a pull request, you agree to license your contribution under `MITNC-1.1`.
- Every `.rs` and `.wgsl` file **must** begin with the exact two-line SPDX header:

```rust
// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE
```

- Any third-party assets or icons added must be documented in [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md).

## Engineering Standards

- **Memory safety:** `#![forbid(unsafe_code)]` is enforced workspace-wide. Do not add `unsafe` blocks or relax workspace lints.
- **Modular files:** Keep modules focused and cohesive (prefer splitting submodules cleanly well before 800 lines).
- **Zero personal data:** Never commit real Matrix IDs, MXC URLs, homeservers, tokens, or personal host/user names in code, tests, fixtures, or docs. Use synthetic placeholders like `@alice:ex`, `!room:ex`, `mxc://ex/123`.
- **Performance discipline:** Preserve Rune `memo(...)` boundaries, `update_if` non-redrawing state updates, lazy room projections, and zero idle GPU burn.

## Verification Before Opening a PR

Run the full workspace verification suite and ensure zero failures and zero warnings:

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

Check that every Rust and WGSL source file carries the SPDX header:

```bash
find bin crates -type f \( -name '*.rs' -o -name '*.wgsl' \) -exec sh -c '
  for f; do
    [ "$(sed -n "1p" "$f")" = "// SPDX-License-Identifier: LicenseRef-MITNC-1.1" ] &&
    [ "$(sed -n "2p" "$f")" = "// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE" ] || {
      echo "Missing or malformed SPDX header: $f"
      exit 1
    }
  done
' _ {} +
```
