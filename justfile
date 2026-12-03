# --- just conventions ---------------------------------------------------------------
# - One runner per repo: no Makefile; scripts stay in package.json/Cargo.toml; CI calls `just`, never the tool underneath.
# - Same recipe names everywhere; add a recipe instead of typing the raw tool.
# - Stages exist where the project has them; a missing stage is exempt, lint and format never.
# - `install` is the only `sudo` recipe. Optional: dev, run, package, clean, update, release.
# - check mirrors CI, lockfiles included (`cargo test --locked`, `bun install --frozen-lockfile`); jobs may narrow it to `just lint` / `just test`.
# - Forwarding recipes are one body line, never the script body; cross-directory work lives here, not in a `package.json` script that `cd`s away.
# - Recipes hold only unguessable knowledge: flags, ordering, env vars, install prefixes, tool versions; not a `cargo build` alias.
# - POSIX `sh` unless fish is needed; no secrets, no network in `check`, no system mutation outside `install`.
# - No recipe installs or downloads tools: call them from PATH; CI pins and installs them.
# - CI jobs that lack a tool narrow `check`, never add an install step to a recipe.
# - Hooks pass file lists to `*-staged` and argument recipes.
# - Edit this header in `~/Projects/.scaffold/template/justfile.jinja` first, then the repos.
# --- end just conventions -----------------------------------------------------------

import? 'format.just'

#----------------------------------------------------------------------
# Verify the project: lint, format check, tests, build and workflows.
default: check

#----------------------------------------------------------------------
# Benchmark suite.
bench:
    bun run bench

#----------------------------------------------------------------------
# Release binary, without installers.
build:
    bun run build

#----------------------------------------------------------------------
# Print the changelog for a tag (`just changelog v1.2.3`).
changelog at:
    cog changelog --at {{ at }}

#----------------------------------------------------------------------
# Everything a release publishes, plus workflow lint.
check:
    #!/bin/sh
    [ -d node_modules ] || { echo "dependencies are not installed: run 'just init'" >&2; exit 1; }
    just check-release workflows

#----------------------------------------------------------------------
# Lint, format check, types, tests and build.
check-release: lint format-check check-types test build

#----------------------------------------------------------------------
# Svelte type check.
check-types:
    bunx svelte-kit sync
    bunx svelte-check --tsconfig ./tsconfig.json --config ./vite.config.ts --tsgo

#----------------------------------------------------------------------
# Remove project build output and dependencies.
clean:
    rm -rf .pkg .svelte-kit build coverage node_modules src-tauri/.svelte-kit src-tauri/gen src-tauri/target website/dist website/public/assets

#----------------------------------------------------------------------
# Verify a commit message file, as the commit-msg hook passes it.
commit-check file *args:
    cog verify --file {{ file }} {{ args }}

#----------------------------------------------------------------------
# Verify commit messages in a range (`just commits origin/main..HEAD`).
commits range="origin/main..HEAD":
    cog check {{ range }}

#----------------------------------------------------------------------
# Test coverage report.
coverage:
    bun run coverage

#----------------------------------------------------------------------
# Upgrade crates in Cargo.toml (requires cargo-edit).
crates:
    cargo upgrade --manifest-path src-tauri/Cargo.toml --verbose

#----------------------------------------------------------------------
# Report which tools the recipes need are missing.
doctor:
    #!/bin/sh
    set -u
    missing=0
    for tool in git cog actionlint zizmor bun cargo typos shfmt taplo yamlfmt; do
        if command -v "$tool" >/dev/null 2>&1; then
            printf 'ok      %s\n' "$tool"
        else
            printf 'MISSING %s\n' "$tool"
            missing=1
        fi
    done
    exit "$missing"

#----------------------------------------------------------------------
# Rewrite frontend and Rust formatting.
format: format-config
    bunx biome check --write .
    cargo clippy --manifest-path src-tauri/Cargo.toml --fix --allow-dirty --all-targets --all-features
    cargo fmt --manifest-path src-tauri/Cargo.toml

#----------------------------------------------------------------------
# Fail if anything needs formatting.
format-check: format-config-check
    bunx biome format .
    cargo fmt --manifest-path src-tauri/Cargo.toml -- --check

#----------------------------------------------------------------------
# rustfmt over a file list, as the pre-commit hook passes it.
format-rust-staged *files:
    cargo fmt --manifest-path src-tauri/Cargo.toml -- {{ files }}

#----------------------------------------------------------------------
# Biome over a file list, as the pre-commit hook passes it.
format-staged *files:
    bunx biome check --write --no-errors-on-unmatched --files-ignore-unknown=true {{ files }}

#----------------------------------------------------------------------
# Regenerate the app icons from src-tauri/icons/icon.png.
icons:
    bunx tauri icon src-tauri/icons/icon.png

#----------------------------------------------------------------------
# Install dependencies from bun.lock and create Cargo.lock.
init:
    bun install
    cargo fetch --manifest-path src-tauri/Cargo.toml

#----------------------------------------------------------------------
# Install the built Arch package with pacman.
install: build pack
    sudo pacman -U --noconfirm ".pkg/MarkdownRS-$(sed -n 's/^pkgver=//p' PKGBUILD)-1-x86_64.pkg.tar.zst"

#----------------------------------------------------------------------
# Typos, Biome and Clippy lint.
lint:
    typos .
    bunx biome lint .
    cargo clippy --manifest-path src-tauri/Cargo.toml --locked --all-targets --all-features -- -D warnings

#----------------------------------------------------------------------
# typos over a file list, as the pre-commit hook passes it (--force-exclude keeps the _typos.toml exclusions).
lint-typos-staged *files:
    typos --force-exclude {{ files }}

#----------------------------------------------------------------------
# makepkg from PKGBUILD into .pkg/.
pack:
    #!/bin/sh
    set -eu
    mkdir -p .pkg
    cp PKGBUILD .pkg/
    cd .pkg
    makepkg -f --noconfirm

#----------------------------------------------------------------------
# Installers in src-tauri/target/release/bundle.
package:
    bun run package

#----------------------------------------------------------------------
# Bump, commit, tag and push the version from conventional commits.
release:
    cog bump --auto

#----------------------------------------------------------------------
# Run the app with hot reload.
run:
    bun run dev

#----------------------------------------------------------------------
# Frontend (Vitest) and Rust test suites.
test:
    bun run test
    cargo test --manifest-path src-tauri/Cargo.toml --locked

#----------------------------------------------------------------------
# Refresh dependencies and Cargo.lock to the latest allowed versions.
update:
    bun update --latest
    cargo upgrade --manifest-path src-tauri/Cargo.toml
    cargo update --manifest-path src-tauri/Cargo.toml --verbose

#----------------------------------------------------------------------
# Website dev server (HMR).
website:
    bun run website

#----------------------------------------------------------------------
# Static website into website/dist.
website-build:
    bunx --bun vite build --config website/vite.config.js

#----------------------------------------------------------------------
# Lint workflows with actionlint and zizmor (auditor persona).
workflows:
    actionlint
    zizmor --offline --persona=auditor .github/workflows
