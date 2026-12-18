# Releasing

Releases are built by GitHub Actions (`.github/workflows/release.yml`) when a tag that starts with `v` is pushed.

1. Update `version` in `Cargo.toml` and run `cargo build` once so that `Cargo.lock` follows.
2. Run the checks locally: `cargo test --locked` and `cargo clippy --all-targets`.
3. Commit, then tag and push. The tag is `v` plus the `version` of `Cargo.toml`. It is read by cargo itself (`cargo pkgid`), so it is the number cargo reads even when the line carries a comment or other spacing; if no version can be read, `V` is left empty and the tag step stops before any tag is made (`${V:?}`). A tag that already exists is never moved: if it exists, `git tag` fails, nothing is pushed, and you pick the next version:
   ```bash
   V="$(cargo pkgid --locked | sed 's/.*[#@]//')"
   case "$V" in [0-9]*.[0-9]*.[0-9]*) echo "v$V" ;; *) echo "no version could be read: '$V'" >&2; V= ;; esac   # check that this is the version you mean
   git tag "v${V:?}" && git push origin main "v$V"
   ```
   As a second guard, the first step of the workflow stops the run when the pushed tag is not `v` plus that version (a bare `v` tag, or a tag that does not match `Cargo.toml`); nothing is built or attached then. This guard was not run on GitHub Actions: only the command was run on this computer.
4. The workflow runs the tests, builds the four files below and creates the GitHub Release for the tag (`gh release create --verify-tag`, so the tag must already exist) and attaches exactly these four files by name:

   | File | Platform |
   |---|---|
   | `star_rank-macos-arm64` | macOS, Apple silicon |
   | `star_rank-macos-x86_64` | macOS, Intel |
   | `star_rank-linux-x86_64` | Linux, x86_64 (built on `ubuntu-22.04`, glibc 2.35; meant for glibc 2.35 or newer, its real minimum is not measured) |
   | `star_rank-windows-x86_64.exe` | Windows, x86_64 (C runtime linked in, see `.cargo/config.toml`) |

5. Open the Release page, check that the four files are there, and download the file for your system. On macOS / Linux: `chmod +x star_rank-<system>` (and, on macOS, `xattr -d com.apple.quarantine star_rank-<system>`, because a browser download is quarantined and macOS may refuse it) and run `./star_rank-<system> --selftest`; on Windows: `.\star_rank-windows-x86_64.exe --selftest`. It must end with `141 passed, 0 failed` (`131 passed, 0 failed` on Windows, which skips the 10 Unix-only checks).

The files are named without a version so that `https://github.com/yasu-ai-jp/star_rank/releases/latest/download/<file>` points to that file in the release that GitHub has chosen as `latest` as long as that release has a file with that name attached.

The Linux file is built on `ubuntu-22.04` (glibc 2.35) so that it is meant to run on machines with glibc 2.35 or newer (the real minimum that the file asks for is not measured; the `objdump` command below measures it); GitHub has announced that the `ubuntu-22.04` runner image will be retired on 2027-04-17, with temporary pauses before that date (https://github.com/actions/runner-images/issues/14254). Move before the pauses: change `os:` in the matrix to the oldest Ubuntu LTS image that is offered, build, read the glibc that the built file needs (`objdump -T star_rank-linux-x86_64 | grep -o 'GLIBC_[0-9.]*' | sort -uV | tail -1`) and update the glibc number in `README.md`, `README.ja.md` and this file. The macOS images `macos-15` and `macos-15-intel` have an announcement too (https://github.com/actions/runner-images/issues/15456): deprecation begins on 2027-08-02 and they are fully unsupported by 2027-11-29; move the two `os:` lines to a newer macOS image before the deprecation date. The Windows file is built with `-C target-feature=+crt-static` (from `.cargo/config.toml`, which `cargo build` in a checkout picks up), so it does not need the Visual C++ redistributable.
