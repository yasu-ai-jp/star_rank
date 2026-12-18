# star_rank — rank GitHub accounts by total stars

[日本語](README.ja.md)

Give it a list of GitHub logins (or a GitHub user search) and it adds up the stars of each account's own public repositories, then writes a ranking as JSON, a standalone HTML page and/or a Markdown table.

**Written in Rust: one binary, no Python or other program to install, and fast to start** (numbers at the bottom). The Linux file is built on Ubuntu 22.04 (glibc 2.35) and is meant for glibc 2.35 or newer (the lowest glibc version the built file itself asks for was not measured); the Windows file has the C runtime linked in, so no Visual C++ redistributable is needed (the Windows file was not run on Windows by the author).

## Install
Download the file for your system from [Releases](https://github.com/yasu-ai-jp/star_rank/releases):

| System | File |
|---|---|
| macOS (Apple silicon) | `star_rank-macos-arm64` |
| macOS (Intel) | `star_rank-macos-x86_64` |
| Linux (x86_64; built with glibc 2.35, see above) | `star_rank-linux-x86_64` |
| Windows (x86_64) | `star_rank-windows-x86_64.exe` |

One-line install. Each command saves to a temporary file first and replaces `~/.local/bin/star_rank` only after the download succeeded, so a failed download keeps your old version. The last step uses `perl` (present on macOS and on most Linux systems) to rename the file onto `star_rank` as one file name, so a folder at that name is refused instead of receiving the file.

macOS, Apple silicon:
```bash
t=; d=~/.local/bin; mkdir -p "$d" && t=$(mktemp "$d/.star_rank.XXXXXX") && curl -fsSL https://github.com/yasu-ai-jp/star_rank/releases/latest/download/star_rank-macos-arm64 -o "$t" && chmod 755 "$t" && perl -e 'rename($ARGV[0],$ARGV[1]) or die "cannot put the file there: $!\n"' "$t" "$d/star_rank" || { [ -n "$t" ] && rm -f "$t"; false; }
```
macOS, Intel:
```bash
t=; d=~/.local/bin; mkdir -p "$d" && t=$(mktemp "$d/.star_rank.XXXXXX") && curl -fsSL https://github.com/yasu-ai-jp/star_rank/releases/latest/download/star_rank-macos-x86_64 -o "$t" && chmod 755 "$t" && perl -e 'rename($ARGV[0],$ARGV[1]) or die "cannot put the file there: $!\n"' "$t" "$d/star_rank" || { [ -n "$t" ] && rm -f "$t"; false; }
```
Linux, x86_64:
```bash
t=; d=~/.local/bin; mkdir -p "$d" && t=$(mktemp "$d/.star_rank.XXXXXX") && curl -fsSL https://github.com/yasu-ai-jp/star_rank/releases/latest/download/star_rank-linux-x86_64 -o "$t" && chmod 755 "$t" && perl -e 'rename($ARGV[0],$ARGV[1]) or die "cannot put the file there: $!\n"' "$t" "$d/star_rank" || { [ -n "$t" ] && rm -f "$t"; false; }
```
Windows (PowerShell). It puts the file in `%LOCALAPPDATA%\star_rank` the same careful way (the old file is replaced with `File.Replace` and an explicit backup file, which is deleted only after the replacement worked, so a failed update leaves the old version or its backup next to it; a failure stops with an error. The author has not run this command on Windows):
```powershell
$d="$env:LOCALAPPDATA\star_rank"; New-Item -ItemType Directory -Force $d -ErrorAction Stop | Out-Null; $t=Join-Path $d ("star_rank." + [guid]::NewGuid() + ".tmp"); $f=Join-Path $d "star_rank.exe"; try { Invoke-WebRequest https://github.com/yasu-ai-jp/star_rank/releases/latest/download/star_rank-windows-x86_64.exe -UseBasicParsing -OutFile $t -ErrorAction Stop; if (Test-Path -LiteralPath $f -PathType Container) { throw "star_rank.exe is a folder" }; if (Test-Path -LiteralPath $f -PathType Leaf) { $b=Join-Path $d ("star_rank." + [guid]::NewGuid() + ".bak"); [System.IO.File]::Replace($t, $f, $b); Remove-Item -LiteralPath $b -ErrorAction Stop } else { [System.IO.File]::Move($t, $f) } } finally { Remove-Item -LiteralPath $t -ErrorAction SilentlyContinue }
```
Then add `~/.local/bin` (macOS / Linux) or `%LOCALAPPDATA%\star_rank` (Windows) to your `PATH`, or run the file by its full path. Check it works:
```bash
~/.local/bin/star_rank --selftest          # Windows: & "$env:LOCALAPPDATA\star_rank\star_rank.exe" --selftest
```
If you download the file in a browser instead (use the file name of your system; macOS arm64 shown), it has no run permission and macOS may refuse it, so run once: `chmod +x star_rank-macos-arm64 && xattr -d com.apple.quarantine star_rank-macos-arm64`, then check it with `./star_rank-macos-arm64 --selftest` (on Linux only the `chmod +x` is needed, with the name `star_rank-linux-x86_64`). To keep it where the one-line install puts it: `t=; d=~/.local/bin; mkdir -p "$d" && t=$(mktemp "$d/.star_rank.XXXXXX") && cp star_rank-macos-arm64 "$t" && chmod 755 "$t" && perl -e 'rename($ARGV[0],$ARGV[1]) or die "cannot put the file there: $!\n"' "$t" "$d/star_rank" || { [ -n "$t" ] && rm -f "$t"; false; }` (it copies into the target folder first, so it also works from another disk; the rename stops with an error if a folder stands at that name, and a link that stands there is replaced, not followed; Windows: `New-Item -ItemType Directory -Force "$env:LOCALAPPDATA\star_rank" -ErrorAction Stop | Out-Null; [System.IO.File]::Move((Resolve-Path star_rank-windows-x86_64.exe).Path, "$env:LOCALAPPDATA\star_rank\star_rank.exe")`, run in the folder you downloaded to; it stops with an error if that file already exists).

Or build it yourself (with a recent stable Rust toolchain):
```bash
cargo install --git https://github.com/yasu-ai-jp/star_rank      # installs `star_rank` into ~/.cargo/bin
# or
git clone https://github.com/yasu-ai-jp/star_rank && cd star_rank && cargo build --release   # the file is target/release/star_rank (Windows: target\release\star_rank.exe)
```
What a build you make yourself needs at run time: `cargo build --release` in a checkout of this repository links the C runtime into the program on Windows x86_64 (MSVC), because the checkout carries `.cargo/config.toml`; on other systems it uses the system's C runtime (on Linux the glibc of your machine). `cargo install --git ...` does not read that file, so on Windows it uses the system's C runtime. The glibc 2.35 build above belongs to the Linux file from Releases only. To use a file you built, run `target/release/star_rank` where it is, or copy it to a place of your own choice (no copy command is given here).

- Reads the public GitHub REST API only (GET). It never writes to GitHub
- Run it daily (cron, GitHub Actions) and pass yesterday's JSON with `--prev` to show the change

## Why
Lists like "developers from one country by total stars" are useful for finding people and projects, but older ranking sites have closed. This tool lets you build your own list from a set of accounts you choose, with numbers anyone can check on GitHub.

## Quick start
```bash
printf 'octocat\n' > users.txt            # one GitHub login per line (the repository has users.example.txt as a sample)
star_rank --selftest                       # offline self test, exit code 0 = pass (the system's temporary folder must already exist, else it fails: `TMPDIR` on Unix, on Windows `TMP` first, then `TEMP`; 141 checks; 131 on Windows, which skips the 10 checks of links, named pipes and file locks)
star_rank --users users.txt --html rank.html --json rank.json --md rank.md
```
On Windows (PowerShell): `Set-Content users.txt octocat`, then `star_rank.exe ...` (or the full path). Open `rank.html` in a browser.

## Usage
```bash
# from a list of logins (one per line, '#' = comment)
star_rank --users users.txt --json rank.json --html rank.html

# from a GitHub user search (GitHub returns at most 1000 users; 100 accounts need a token, see below)
star_rank --search "location:Japan" --max 100 --json rank.json

# render again from a saved JSON (no network)
star_rank --from-json rank.json --html rank.html --md rank.md --title "My ranking"

# show the change since an earlier run
star_rank --users users.txt --prev rank_yesterday.json --json rank_today.json --html rank.html
```

| Option | Meaning |
|---|---|
| `--users FILE` / `--search QUERY` / `--from-json FILE` | where the accounts come from (choose one). A `--users` file may list at most 1000 different logins (counted after repeated logins are dropped; more stops with exit 2, before any request) |
| `--json` / `--html` / `--md` | files to write (at least one, all different, none of them an input file; names are compared without case and Unicode normalization differences). The folder must exist |
| `--prev FILE` | an earlier JSON data file written by this tool (only when collecting, not with `--from-json`); fills the "Change" column (empty when the account was not in it, or when either total is truncated) |
| `--max N` | max accounts from `--search` (1-1000, default 100; other values stop with exit 2). If GitHub repeats a login across result pages and the search ends short of the number it announced, you get fewer and a note goes to stderr |
| `--max-pages N` | max pages of 100 repositories per account (1-50, default 10) |
| `--wait SEC` | pause between API requests (0-60, default 0) |
| `--title TEXT` | page title (max 200 characters) |

## How it counts
- Stars of repositories the account owns. Forks are excluded. Archived repositories are included
- Accounts with the same total share a rank. Ties are listed by login
- No follower count is used or written. The program asks only the public endpoints (the account's profile, its repository list, and the user search), but GitHub's answer to the profile request can contain more than public data (with your own token, the real follower count even for a private profile). The program receives and parses that answer, and takes from it only `login`, `id`, `name`, `type` and `public_repos`; the rest (the response is held in memory until that account's reading is finished) is never used for the ranking, never kept in the result and never written to any output. A repository whose owner id differs from the profile's id (the login was taken over between the two requests) makes the account be read again, and after 3 tries it stops with exit code 3
- If an output file is replaced by another file between the check and the opening, nothing is written (exit 2) on Linux and macOS: the opened file is compared with the checked one (device and inode). On Windows the name is not looked at beforehand at all: the file is opened first (the existing file is tried first; only when there is none, a new one is created exclusively, so a file that appears in between is not replaced) and everything is decided on that opened file (a link or other reparse point is refused, it must be a regular file, not an input file, not the same file as another output; compared by volume and 64-bit file index, which Microsoft does not guarantee to be unique on ReFS volumes, so the identity checks are meant for NTFS), so there is no earlier file that could be swapped for another; paths of the device namespace (`\\.\...`) are refused On every system an output file that is a hard link of an input file is refused (exit 2), and so are two outputs that turn out to be one file (another spelling of the same path, a hard link, a `\\?\` path on Windows): nothing is written
- `--wait` also holds back the request that follows a redirect
- The rank is by the stars that were counted, so an account marked `*` (a lower bound) can rank below the place it would take if all its pages were read
- On Windows there is no flock; the output file is opened so that no other process can write to it, rename it or delete it while this program holds it (a share mode that allows only reading), and it is written in place through that opened file, so its access list (ACL), owner and hard links stay. A second run on the same file, or a program that holds it open in a way that does not fit this share mode (for example for writing without sharing), stops this run with exit 2; a program that has it open for reading can stay only if it also allows others to write to it (this program opens it for writing, so the other side's share mode must permit that)
- On Unix the lock (flock) only keeps out other writers that take the lock on the same file (another run of this tool). It does not guard the name: if, after the file has been opened, an editor or another program puts a different file under the same name (a rename), this program goes on writing into the file it opened, which no longer has that name, and still reports `wrote` for the name; the new file under that name does not get the table. (The Python version behaves the same.) Windows is different: while this program holds the file, its name cannot be replaced (see above)
- On a Unix file system without file locks an existing output file is not touched: the run stops with exit 2 before anything is written, because nothing there would stop a second writer (write to a new file name instead; a NEW file is still created and written there, exclusively created)
- A login that is not valid is never printed in an error (a token pasted into the list by mistake must not reach a log); only its line number and length are shown
- A repository that appears on two pages (because the list changed while reading) is counted once. The number read must equal the account's public repository count (when the profile gives one; for a total cut off at `--max-pages` it must be below that count), and an account whose first page is full (100 repositories or more), or whose total is a lower bound `*`, is read twice and both readings must agree in every account's repositories (id, name, fork flag and star count) and in whether the list was cut off (the description is taken from the first reading). If not, it starts over (3 tries in all) and then stops with exit code 3 instead of writing a wrong total.
- An account listed under its old and its new name (or renamed while the list is read) is counted once; a note goes to stderr
- Logins files and JSON files may start with a UTF-8 byte-order mark; the text must be UTF-8
- `--from-json` checks the data (no repeated login or account id, a top repository cannot have more stars than the total, no change on a lower-bound total, a change cannot be larger than the total, `repos_counted` cannot exceed `public_repos`, and stars or a top repository cannot go with a `public_repos` or `repos_counted` that is 0, one counted repository must hold all the stars, and the stars cannot exceed `repos_counted` times the top repository's stars); counts that the file does not have stay empty (`null`, blank in the tables) instead of being written as 0, recomputes the ranks, and writes JSON, HTML and Markdown from that one checked copy, so the three always agree
- The rank is always computed from the stars, also when rendering from a saved JSON
- `--prev` compares by login and, when both files have it, the account id (a login taken over by another account gets no change)
- Up to `--max-pages` × 100 repositories per account. Beyond that, the total is marked with `*` (a lower bound)
- Organizations can be listed too (marked `Organization` in the JSON)

## Token and rate limit
Without a token GitHub allows 60 requests per hour. Each account needs at least 2 requests (profile and repository list), plus 1 more after every full page of 100 repositories (also when it stops at `--max-pages`, to see whether more exist). An account with 100 or more repositories is read twice (see Counting), so it needs about twice as many. A search needs 1 request per 100 results (plus 1 more to see that nothing follows, only when the last page read is full and more accounts than that were asked for with `--max`) and has its own limit (10 per minute without a token, 30 with one). For more, set a token in the environment:
```bash
export GITHUB_TOKEN=...   # a fine-grained token with no extra permissions is enough (public data only)
```
The token is read only from `GITHUB_TOKEN`, sent only to `https://api.github.com` (redirects to any other host are refused), and never printed or written to a file.

TLS: the program trusts the public CA roots built into it (the Mozilla list) and does not read your operating system's certificate store. Behind a proxy that re-signs HTTPS with a private CA, requests fail with `network or response error` (exit code 3).

Proxy: for its HTTPS requests the program uses the proxy named in `https_proxy` or `HTTPS_PROXY`, the way Python's urllib does, and only a plain `http://host:port` proxy (a value without `://` is taken as `http://`; a port that is written must be 1 to 65535, else the run stops as below, and it never turns into port 80; a port left out means 80). The name is matched in any case (`Https_Proxy` works too). If several spellings are set, a name whose last part is written in small letters (`https_proxy`, `HTTPS_proxy`) beats the others (`HTTPS_PROXY`, `Https_Proxy`, ...); among spellings of the same kind, the one that comes later in the list of environment variables wins, and that order depends on the system (on Windows the name case is not told apart, as in Python; this was not tried on Windows). Set only one spelling to be sure. A variable that is set but empty means "no proxy" for itself. It also hides the other spellings only on Unix, and only when it is the variable whose name ends in small letters `_proxy` (`https_proxy=`); an empty `HTTPS_PROXY` does not hide a `https_proxy` that is set, and that one is used. To make sure that no proxy is used, unset every spelling (`https_proxy`, `HTTPS_proxy`, `HTTPS_PROXY`, ...) instead of setting one of them to empty. `ALL_PROXY`, `HTTP_PROXY` and `NO_PROXY` are not read (so a proxy is also used for `api.github.com` when `NO_PROXY` names it), and neither are the proxy settings of macOS or Windows. If the value is of another kind (for example `socks5://...`) or cannot be read as text, every request fails at once with `network or response error ... ProxyError` (exit code 3) and nothing is sent: the program never falls back to a direct connection. If you reach the Internet only through a proxy that is set in the system settings, set the variable yourself, e.g. `export HTTPS_PROXY=http://host:port`.

## Exit codes
| Code | Meaning |
|---|---|
| 0 | done |
| 1 | done, but some logins were not found (listed on stderr and in `missing` in the JSON) |
| 2 | bad input or a file problem (invalid login, a search that found no accounts, a key repeated in a JSON file, unreadable file, edited JSON with wrong values, missing output folder, cannot write, ...). If several outputs are given, all of them are opened and locked first and written only when every one could be opened: a failure at that stage writes nothing (a new file that was already created stays empty and is named). Two runs of this tool writing the same existing file at the same time: the second stops here (flock on Unix; on Windows the share mode of the open does it) |
| 3 | API or network error, including the rate limit and incomplete search results. Nothing is written |

The codes above are for collecting and rendering. `--selftest` exits with 0 when every check passed and 1 when at least one failed. A check that cannot run counts as failed, and the run goes on to the end (the temporary folder is still removed): this includes a temporary folder that cannot be used, that cannot hold symbolic links and hard links (some FAT / exFAT volumes), named pipes, or that cannot lock a file (`flock` fails, as on some network volumes); point `TMPDIR` (Windows: `TMP`, which comes before `TEMP`) to a folder that can.

## Safety notes
- Names, descriptions and the title are HTML-escaped. The page has a strict Content-Security-Policy (no scripts, no external images) and links only to `github.com`
- Logins are accepted as ASCII letters, digits and single hyphens (1-39 characters, starting with a letter or digit, no hyphen at the end; GitHub's rule for ordinary accounts) and repository names as letters, digits, `.`, `_` and `-`; this is checked also when rendering from an edited JSON file. A login with an underscore (such as the names of Enterprise Managed Users) is not supported: in a list or a JSON file it stops the run with exit 2, and in search results it is left out
- A new output file is created exclusively: a file that appears at that name meanwhile is never replaced (the run stops with exit code 2, run it again). If a write fails halfway nothing is deleted, and the message names the file that may be incomplete. On Linux and macOS an existing output file is overwritten in place, so its permissions, owner, ACL and hard links stay as they were (special bits such as set-uid are cleared by the operating system when a file is written); on Windows it is also written in place, with the share mode described in How it counts; where Unix file locks do not work, an existing file is not updated at all (exit 2, see How it counts); the text is encoded before anything is touched, so an encoding error never damages the old file, but a disk error halfway through an in-place write can leave a short file. It refuses to write when the output path is a symbolic link, a directory or anything that is not a regular file (a named pipe, a device), and does not create folders. Folders in the path are followed as the operating system resolves them (`link/..` included); if you write several files and one fails, the ones before it are already written

## Limits
- Stars change all the time; the numbers are as of the time in the page
- `--search` depends on what GitHub's user search returns (location is free text set by each user)
- Private repositories and stars on repositories owned by other accounts are not counted
- In the Markdown output, a URL or e-mail address written in a title, display name or repository description may be shown as a link by Markdown viewers (the HTML page shows it as plain text)
- If you publish a ranking of other people, use only public data and respect any request to be removed. When it collects, this tool asks only public endpoints (see How it counts for what the profile answer may carry). `--from-json` shows whatever the JSON file says (values that someone edited too); it does not check where the numbers came from, which is why the outputs then say they come from a saved file (see below)
- The Windows build is not run on Windows by the author: the share-mode lock, the file-identity comparison and the in-place write described above are written from Microsoft's documentation and have not been checked on Windows at all so far. The release workflow is set to build the Windows file and to run `cargo test` on a Windows machine before it does; it has not run yet (the first tag will be its first run, and this sentence will be updated with what it showed). Even then its tests would not test the share mode against a second process, the ACL or paths such as `\\?\`. Run it once at a time
- On Windows a program that keeps the output file open without sharing (some editors, a virus scanner for a moment) makes the run stop with exit 2; close it and run again
- Where the source of the numbers is said: a fresh collection writes `"source": "GitHub REST API (public data)"` in the JSON and "Source: GitHub REST API" in the HTML; the Markdown has no source line. When `--from-json` renders a saved file (values you may have edited by hand), the JSON `source` is "saved JSON file, re-rendered by star_rank --from-json (values not checked against GitHub)", the HTML says "Source: a saved JSON file, re-rendered (the values are not checked against GitHub)" and the Markdown gets the sentence "Re-rendered from a saved JSON file (the values are not checked against GitHub)." These sentences do not check the numbers either; a person who edits the values can edit the sentence too
- Where file locks do not work (some network drives, some container mounts), an existing output file is refused (exit 2) and only new file names can be written. Run it once at a time anyway: two runs that write different new files in the same moment are not coordinated with each other

## How it was checked
The 141 checks of `--selftest` are the self test of the earlier Python version of this tool, ported one by one (one of them, the replace-by-rename without file locks, was changed to match the last difference listed below; all pass; they use a fake GitHub, never the real one). The same inputs were also run through both versions (516 of them: collecting with a fake GitHub, `--search`, `--prev`, logins files, output files, options, and edited or broken JSON files). Of the 516, 509 gave identical exit codes, written files and messages, and 7 differ on purpose (the differences below; for those the comparison checks that they differ, not every detail of how). The messages were compared after the program name and some line wrapping and spacing of the usage text were normalized (the spacing normalization was applied only to the cases that compare the usage text). For the runs with `--from-json`, the sentences that say "saved file" (listed below) were put back to the Python version's wording before comparing; nothing else was changed. Where this version differs from the Python one:
- A file name or option that is not valid UTF-8 stops the run with exit code 2 (it is never read as another name).
- A file name given as an empty text (`--json ""`, an unset shell variable for example) stops the run with exit code 2; the Python version took it as "not given" and quietly left that output out.
- When an account is listed under its old and its new name, it is counted once with the later reading (the one that carries the current name); the Python version kept the earlier one.
- A whole number in a JSON data file that does not fit in 128 bits (about 39 digits) is read as a non-whole number: it is refused where a count is needed (for example `stars`) and ignored in other fields. A lone surrogate escape (`"\ud800"`) anywhere in a file read with `--from-json` stops the run with exit code 2 (the Python version stops only if that text is written); in a `--prev` file it is ignored, as in the Python version.
- A date-time in a saved JSON file read with `--from-json` must have its year in ASCII digits: with a full-width year (for example `２０２６-01-02T03:04:05Z`) this version cannot read it and stops with exit code 2, while the Python version reads it. When you move such a file from the Python version, change the year to ASCII digits.
- It trusts the CA roots built into the program (see Token and rate limit).
- The 20 seconds of waiting is a limit for one whole request, body included; the Python version gave 20 seconds to each wait on the connection, so it could wait longer for an answer that arrives in small pieces.
- Re-rendering a saved JSON file (`--from-json`) says in every output that the values come from a saved file; the Python version wrote the same "GitHub REST API" text as for a fresh collection. The Markdown output has an extra sentence in that case.
- Two outputs that are one file by another name (a hard link, another spelling of a path) are refused with exit 2 before anything is written.
- On Windows an existing output file is written in place under a share mode that excludes other writers (the Python version has no such lock there). The Windows build is made by the release workflow; it was not run on Windows by the author.
- Where Unix file locks do not work, an existing output file is not replaced by a rename (the Python version does that); this version stops with exit 2 and writes nothing.

## Speed
Measured on one computer (Apple M1 Max, macOS, Python 3.10.7 for the Python version, release build for this one): `--from-json` with a file of 500 accounts (5 repositories each) writing JSON, HTML and Markdown took 160 to 172 ms with the Python version and 14 to 27 ms with this one (three sets of 15 starts each, the median of each set; every run exited 0; the load on the computer was not measured). The time is from start to exit, so it includes the start of the Python interpreter for the Python version. It does not include GitHub's response time (the time of a real run with the network was not measured).

## License
MIT (see `LICENSE`).
