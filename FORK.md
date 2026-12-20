# Fork notes

Fork of [forgejo-cli](https://codeberg.org/forgejo-contrib/forgejo-cli) (`fj`) that adds a gh-style
`--attach FILE[#ALT]` to `pr create`, `pr comment`, `pr edit body`, `issue create`, `issue comment`
and `issue edit body` (code in `src/attach.rs`). Upstream forbids LLM-written contributions, so this
stays a fork.

- `main` mirrors upstream `main`; `homelab` is the latest upstream release tag plus our commits (`--attach`, and an ssh_config fix for `pr create`).
- Installed with `brew install mm53bar/tap/forgejo-cli` (formula in `mm53bar/homebrew-tap`).

## Moving to a new upstream release

```sh
git fetch upstream --tags
git rebase --onto vX.Y.Z v0.7.0 homelab   # replace v0.7.0 with the tag homelab is based on now
cargo test && cargo build --release
git tag -a vX.Y.Z-homelab.1 -m "vX.Y.Z + --attach"
git push -f origin homelab && git push origin vX.Y.Z-homelab.1 upstream/main:refs/heads/main
curl -sL https://github.com/mm53bar/forgejo-cli/archive/refs/tags/vX.Y.Z-homelab.1.tar.gz | shasum -a 256
```

Then update `url`, `version` and `sha256` in the tap's `Formula/forgejo-cli.rb`, push, and
`brew upgrade mm53bar/tap/forgejo-cli`. Drop the fork if upstream ships attachments (issue #709).
