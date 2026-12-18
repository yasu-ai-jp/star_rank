# star_rank — GitHub のアカウントをスターの合計で並べる

[English](README.md)

GitHub のログイン名の一覧(または GitHub の利用者検索)を渡すと、各アカウントが持つ公開リポジトリのスターを足し上げ、順位表を JSON・HTML 1枚・Markdown の表で書き出します。

**Rust 製。単一のバイナリで、Python も他のプログラムも入れる必要はありません。起動も速いです**(数字は下の方)。Linux のファイルは Ubuntu 22.04(glibc 2.35)で組んでいて、glibc 2.35 以上を想定しています(組んだファイル自体が求める glibc の最低の版は測っていません)。Windows のファイルは C ランタイムを中に組み込んであるので、Visual C++ の再頒布パッケージは要りません(Windows 版は作者が Windows では動かしていません)。

## インストール
[Releases](https://github.com/yasu-ai-jp/star_rank/releases) から、お使いの環境のファイルを落とします。

| 環境 | ファイル |
|---|---|
| macOS(Apple silicon) | `star_rank-macos-arm64` |
| macOS(Intel) | `star_rank-macos-x86_64` |
| Linux(x86_64・glibc 2.35 で組んだ物。上を参照) | `star_rank-linux-x86_64` |
| Windows(x86_64) | `star_rank-windows-x86_64.exe` |

1行インストール。どれも、まず一時ファイルに落とし、落とせた時だけ `~/.local/bin/star_rank` を置き換えるので、落とせなくても前の版は残ります。最後の手順は `perl`(macOS と、たいていの Linux に入っています)で、ファイルを `star_rank` という1つのファイル名へ名前の付け替えで置くので、その名前にフォルダがあれば、その中へ入れずに断ります。

macOS(Apple silicon):
```bash
t=; d=~/.local/bin; mkdir -p "$d" && t=$(mktemp "$d/.star_rank.XXXXXX") && curl -fsSL https://github.com/yasu-ai-jp/star_rank/releases/latest/download/star_rank-macos-arm64 -o "$t" && chmod 755 "$t" && perl -e 'rename($ARGV[0],$ARGV[1]) or die "cannot put the file there: $!\n"' "$t" "$d/star_rank" || { [ -n "$t" ] && rm -f "$t"; false; }
```
macOS(Intel):
```bash
t=; d=~/.local/bin; mkdir -p "$d" && t=$(mktemp "$d/.star_rank.XXXXXX") && curl -fsSL https://github.com/yasu-ai-jp/star_rank/releases/latest/download/star_rank-macos-x86_64 -o "$t" && chmod 755 "$t" && perl -e 'rename($ARGV[0],$ARGV[1]) or die "cannot put the file there: $!\n"' "$t" "$d/star_rank" || { [ -n "$t" ] && rm -f "$t"; false; }
```
Linux(x86_64):
```bash
t=; d=~/.local/bin; mkdir -p "$d" && t=$(mktemp "$d/.star_rank.XXXXXX") && curl -fsSL https://github.com/yasu-ai-jp/star_rank/releases/latest/download/star_rank-linux-x86_64 -o "$t" && chmod 755 "$t" && perl -e 'rename($ARGV[0],$ARGV[1]) or die "cannot put the file there: $!\n"' "$t" "$d/star_rank" || { [ -n "$t" ] && rm -f "$t"; false; }
```
Windows(PowerShell)。`%LOCALAPPDATA%\star_rank` に、同じく慎重に置きます(古いファイルは `File.Replace` と、はっきり名前を付けた控えのファイルで置き換えます。控えは置き換えがうまくいった後でだけ消すので、更新に失敗しても古い版かその控えが隣に残ります。失敗したらエラーで止まります。作者はこのコマンドを Windows では動かしていません):
```powershell
$d="$env:LOCALAPPDATA\star_rank"; New-Item -ItemType Directory -Force $d -ErrorAction Stop | Out-Null; $t=Join-Path $d ("star_rank." + [guid]::NewGuid() + ".tmp"); $f=Join-Path $d "star_rank.exe"; try { Invoke-WebRequest https://github.com/yasu-ai-jp/star_rank/releases/latest/download/star_rank-windows-x86_64.exe -UseBasicParsing -OutFile $t -ErrorAction Stop; if (Test-Path -LiteralPath $f -PathType Container) { throw "star_rank.exe is a folder" }; if (Test-Path -LiteralPath $f -PathType Leaf) { $b=Join-Path $d ("star_rank." + [guid]::NewGuid() + ".bak"); [System.IO.File]::Replace($t, $f, $b); Remove-Item -LiteralPath $b -ErrorAction Stop } else { [System.IO.File]::Move($t, $f) } } finally { Remove-Item -LiteralPath $t -ErrorAction SilentlyContinue }
```
そのあと `~/.local/bin`(macOS / Linux)か `%LOCALAPPDATA%\star_rank`(Windows)を `PATH` に入れるか、フルパスで動かします。動くかの確認:
```bash
~/.local/bin/star_rank --selftest          # Windows: & "$env:LOCALAPPDATA\star_rank\star_rank.exe" --selftest
```
ブラウザで落とした場合は(ファイル名は環境に合わせます。macOS arm64 の例)、実行権限が無く macOS に止められることがあるので、1回 `chmod +x star_rank-macos-arm64 && xattr -d com.apple.quarantine star_rank-macos-arm64` を実行し、`./star_rank-macos-arm64 --selftest` で確かめます(Linux は `star_rank-linux-x86_64` に `chmod +x` だけで足ります)。1行インストールと同じ場所に置くなら `t=; d=~/.local/bin; mkdir -p "$d" && t=$(mktemp "$d/.star_rank.XXXXXX") && cp star_rank-macos-arm64 "$t" && chmod 755 "$t" && perl -e 'rename($ARGV[0],$ARGV[1]) or die "cannot put the file there: $!\n"' "$t" "$d/star_rank" || { [ -n "$t" ] && rm -f "$t"; false; }`(置き先のフォルダの中へ先に写すので、別のディスクからでも使えます。その名前にフォルダがあればエラーで止まります。そこにリンクがあれば、たどらずにリンクごと置き換えます。Windows は、落としたフォルダで `New-Item -ItemType Directory -Force "$env:LOCALAPPDATA\star_rank" -ErrorAction Stop | Out-Null; [System.IO.File]::Move((Resolve-Path star_rank-windows-x86_64.exe).Path, "$env:LOCALAPPDATA\star_rank\star_rank.exe")`。そのファイルが既にあればエラーで止まります)。

自分で組むこともできます(新しめの安定版 Rust で):
```bash
cargo install --git https://github.com/yasu-ai-jp/star_rank      # `star_rank` が ~/.cargo/bin に入ります
# または
git clone https://github.com/yasu-ai-jp/star_rank && cd star_rank && cargo build --release   # できるファイルは target/release/star_rank(Windows は target\release\star_rank.exe)
```
自分で組んだ物が動くのに要る物:このリポジトリを取り出して `cargo build --release` すると、Windows x86_64(MSVC)では、取り出した中に `.cargo/config.toml` があるので C ランタイムをプログラムの中に入れて組みます。ほかの環境ではシステムの C ランタイム(Linux では手元の glibc)を使います。`cargo install --git ...` はそのファイルを読まないので、Windows ではシステムの C ランタイムを使います。上の glibc 2.35 で組んだという話は、Releases の Linux のファイルだけのものです。自分で組んだファイルは、`target/release/star_rank` をそのまま使うか、好きな場所へ自分で写してください(ここには写すコマンドを書きません)。

- 公開の GitHub REST API を読むだけ(GET)。GitHub へは何も書きません
- 毎日動かし(cron・GitHub Actions)、前日の JSON を `--prev` で渡すと増減も出ます

## なぜ
「ある国の開発者をスターの合計で並べた表」は人やプロジェクトを探すのに役立ちますが、古い順位サイトは閉じました。この道具なら、自分で選んだアカウントの表を、誰でも GitHub で確かめられる数字で作れます。

## すぐ試す
```bash
printf 'octocat\n' > users.txt            # 1行に1つ、GitHub のログイン名(見本はリポジトリの users.example.txt)
star_rank --selftest                       # 通信しない自己検査。終了コード 0 = 合格(システムの一時フォルダが既にあることが要ります(Unix は `TMPDIR`、Windows は `TMP`、無ければ `TEMP`)。無ければ失敗で終わります。141項目。Windows では、リンク・名前付きパイプ・ファイルロックの10項目を飛ばして131項目)
star_rank --users users.txt --html rank.html --json rank.json --md rank.md
```
Windows(PowerShell)では `Set-Content users.txt octocat` のあと `star_rank.exe ...`(またはフルパス)。`rank.html` をブラウザで開きます。

## 使い方
```bash
# ログイン名の一覧から(1行に1つ・# から後は注)
star_rank --users users.txt --json rank.json --html rank.html

# GitHub の利用者検索から(GitHub が返すのは最大1000人。100人ならトークンが要ります。下を参照)
star_rank --search "location:Japan" --max 100 --json rank.json

# 保存した JSON から描き直す(通信しない)
star_rank --from-json rank.json --html rank.html --md rank.md --title "わたしの順位表"

# 前回からの増減を出す
star_rank --users users.txt --prev rank_yesterday.json --json rank_today.json --html rank.html
```

| 指定 | 意味 |
|---|---|
| `--users FILE` / `--search QUERY` / `--from-json FILE` | アカウントの出どころ(どれか1つ)。`--users` の名簿は重複を除いて1000人まで(超えると、通信の前に終了コード 2) |
| `--json` / `--html` / `--md` | 書き出すファイル(1つ以上・互いに別のファイル・入力のファイルとも別。名前は大文字小文字と Unicode の表記の違いを区別せずに比べます)。フォルダは先にある必要があります |
| `--prev FILE` | この道具で書いた前回の JSON(集計する時だけ。`--from-json` とは使えません)。「Change」の列を埋めます(前回にいないアカウントと、どちらかの合計が下限の値(`*`)の時は空) |
| `--max N` | `--search` で取る最大の人数(1〜1000・既定 100。範囲外は終了コード 2 で止まります)。GitHub が同じログイン名を別のページで繰り返し、検索が GitHub の言う件数に届かずに終わった時は人数が減り、標準エラーに注意を出します |
| `--max-pages N` | 1アカウントで読む最大ページ数。1ページ100リポジトリ(1〜50・既定 10) |
| `--wait SEC` | API の呼び出しの間の待ち(0〜60秒・既定 0) |
| `--title TEXT` | ページの題(200字まで) |

## 数え方
- そのアカウントが持つリポジトリのスター。フォークは数えません。アーカイブ済みは数えます
- 合計が同じなら同じ順位。並びはログイン名順
- フォロワー数は使わず、書きません。この道具が呼ぶのは公開のエンドポイント(アカウントのプロフィール・リポジトリの一覧・利用者検索)だけですが、プロフィールの要求への GitHub の答えには、公開の情報より多い物が入ることがあります(自分のトークンで読むと、非公開のプロフィールでも実際のフォロワー数が返ります)。この道具はその答えを受け取って読み取りますが、使うのは `login`・`id`・`name`・`type`・`public_repos` だけで、残り(その答えは、そのアカウントを読み終えるまでメモリに持ちます)は、順位に使わず、結果に残さず、どの出力にも書きません。リポジトリの持ち主の ID がプロフィールの ID と違う(2つの呼び出しの間にログイン名が別のアカウントに移った)ときは、そのアカウントを読み直し、3回目でも違えば終了コード 3 で止まります
- 確認と開く間に出力先が別のファイルに替わった時は、Linux と macOS では何も書きません(終了コード 2)。開いたファイルと確認したファイルを(デバイスと inode で)突き合わせます。Windows では、先に名前を見ることはしません。先に開き(まず既にあるファイルを開こうとし、無い時だけ新しいファイルを排他的に作ります。間に現れたファイルは置き換えません)、開いたそのファイルで全部を決めます(リンクなどの再解析ポイントは断る・ふつうのファイルであること・入力ファイルでないこと・ほかの出力と同じファイルでないこと。ボリュームと64ビットのファイルインデックスで見ます。ReFS ではこの番号が一意とは Microsoft が保証していないので、同一性の確認は NTFS を想定しています)。先に見る確認が無いので、確認した物と開いた物のずれは起きません。デバイス名前空間のパス(`\\.\...`)は断ります。どの環境でも、入力ファイルのハードリンクだった時、また2つの出力が実は同じファイルだった時(同じ場所の別の書き方・ハードリンク・Windows の `\\?\` 付きの形)は、何も書かず終了コード 2 で止まります
- `--wait` は、リダイレクト先への要求の前にも効きます
- 順位は数えたスターで決めるので、`*`(下限の値)の付いたアカウントは、全部のページを読んだ時の順位より下になることがあります
- Windows には flock が無いので、出力ファイルは、掴んでいる間はほかのプロセスが書くことも名前を替えることも消すこともできない開き方(読むことだけを許す共有モード)で開き、その開いたファイルの中身をその場で書き換えます。アクセス権(ACL)・所有者・ハードリンクはそのままです。同じファイルへの2回目の実行や、この共有モードに合わない開き方(たとえば共有せずに書き込みで開く)でそのファイルを開いたままのプログラムがあると、この実行は終了コード 2 で止まります。読むために開いているプログラムでも、書き込みを許す共有で開いていれば共存できます(この道具は書き込みで開くので、相手側の共有モードがそれを許している必要があります)
- Unix のロック(flock)が止めるのは、同じファイルにロックを取る別の書き手(この道具の別の実行)だけで、名前は守りません。ファイルを開いた後に、エディタなどが同じ名前で別のファイルを置き換える(rename する)と、この道具は開いた元のファイル(もうその名前ではありません)に書き続け、その名前に対しても `wrote` と表示します。その名前の新しいファイルには順位表が入りません(Python 版も同じです)。Windows は違い、この道具がファイルを掴んでいる間は名前を差し替えられません(上を見てください)
- Unix でファイルロックの無いファイルシステムでは、既にある出力ファイルには触りません。何も書く前に終了コード 2 で止まります(そこでは、書いている間の2つ目の書き手を止められないため)。別の新しい名前に書いてください。新しいファイルは、そこでも排他的に作って書きます
- 正しくないログイン名は、エラーにも書きません(名簿に誤って貼ったトークンがログに残らないように)。行番号と長さだけを出します
- 読んでいる間に一覧が動いて2つのページに出たリポジトリは、1回だけ数えます。読んだ数がアカウントの公開リポジトリ数と合うこと(プロフィールに数がある時。`--max-pages` で打ち切った合計は、読んだ数がその数より少ないこと)、また1ページ目が満杯(100以上)のアカウント(合計が下限の値 `*` のアカウントも)は2回読んで、2回の間でリポジトリごとの識別子・名前・fork かどうか・スター数と、一覧が打ち切られたかどうかが同じことを確かめます(説明文は1回目の読み取りの物を使います)。合わない時は最初からやり直し(合わせて3回まで)、まだ合わなければ誤った合計を書かずに終了コード 3 で止まります。
- 旧名と新名の両方が名簿にある・読んでいる間に改名された同じアカウントは、1回だけ数えます(標準エラーに注意を出します)
- 名簿と JSON は、先頭に UTF-8 の BOM があっても読めます(文字コードは UTF-8)
- `--from-json` は、同じログイン名や同じアカウント ID の重複・合計より多いスターの最多リポジトリ・下限の値に付いた増減・合計より大きい増減・公開リポジトリ数より多い `repos_counted`・スターや最多リポジトリがあるのに、あるほうの `public_repos` か `repos_counted` が 0・集計1件なのに最多リポジトリが合計と違う・合計が `repos_counted` × 最多リポジトリのスターより大きい、を断り、ファイルに無い数は 0 と書かず空(`null`・表では空欄)のままにし、順位を計算し直して、JSON・HTML・Markdown を確かめた1つの物から書きます(3つの順位がいつも同じになります)
- 順位はいつもスターから計算します(保存した JSON から描く時も)
- `--prev` はログイン名と、両方にある時はアカウントの ID で照合します(ログイン名が別のアカウントに移った時は増減を出しません)
- 1アカウントにつき `--max-pages` × 100 リポジトリまで。超えた分がある時は合計に `*` を付けます(下限の値)
- 組織(Organization)も並べられます(JSON に `Organization` と出ます)

## トークンと回数の上限
トークンなしだと GitHub は1時間に60回までです。1アカウントで最低2回(プロフィールとリポジトリの一覧)、さらに100リポジトリで満杯のページの後ごとに1回(`--max-pages` で止まる時も、続きがあるかを見るためにもう1回)使います。100リポジトリ以上のアカウントは2回読む(「数え方」を見てください)ので、その約2倍です。検索は100人ごとに1回(最後に読んだページが満杯で、`--max` がそれより多い時だけ、続きが無いかの確認にもう1回)で、別の上限があります(トークンなしで毎分10回・ありで毎分30回)。もっと使う時は環境変数にトークンを入れます:
```bash
export GITHUB_TOKEN=...   # 追加の権限なしの fine-grained token で足ります(公開の情報だけ)
```
トークンは `GITHUB_TOKEN` からだけ読み、`https://api.github.com` にだけ送ります(ほかの場所へのリダイレクトは断ります)。画面にもファイルにも出しません。

TLS:プログラムに組み込んだ公開の認証局の一覧(Mozilla の一覧)を信頼し、OS の証明書の保管場所は読みません。HTTPS を私的な認証局で付け替えるプロキシの内側では、`network or response error` で失敗します(終了コード 3)。

プロキシ:HTTPS の要求には、Python の urllib と同じく、環境変数 `https_proxy` か `HTTPS_PROXY` に書かれたプロキシを使います。使えるのは ふつうの `http://ホスト:ポート` のプロキシだけです(`://` の無い値は `http://` と見なします。ポートを書く時は 1〜65535 でなければならず、そうでなければ下のとおり止まります。80番に読み替えることはしません。ポートを書かなければ 80 です)。名前は大文字小文字を問わず読みます(`Https_Proxy` も使えます)。複数の綴りを設定した時は、名前の最後の部分が小文字の物(`https_proxy`・`HTTPS_proxy`)がほかの物(`HTTPS_PROXY`・`Https_Proxy` など)に勝ちます。同じ種類の綴りが複数ある時は、環境変数の並びで後ろにある方が勝ち、その並びは環境で決まります(Windows では名前の大小を区別しません。Python と同じ作りですが、Windows では試していません)。確実にするには、綴りを1つだけ設定してください。設定されていても空の変数は、その変数自身については「プロキシ無し」の意味です。ほかの綴りも打ち消すのは、Unix で、名前の末尾が小文字の `_proxy` の変数(`https_proxy=`)が空のときだけです。空の `HTTPS_PROXY` は、設定されている `https_proxy` を打ち消さず、そちらが使われます。プロキシを使わないようにするには、空にするのでなく、すべての綴り(`https_proxy`・`HTTPS_proxy`・`HTTPS_PROXY` など)を unset してください。`ALL_PROXY`・`HTTP_PROXY`・`NO_PROXY` は読まず(`NO_PROXY` が `api.github.com` を挙げていてもプロキシを使います)、macOS や Windows のシステムのプロキシ設定も読みません。値が別の種類(たとえば `socks5://...`)だったり、文字として読めなかったりすると、何も送らずにすぐ `network or response error ... ProxyError` で失敗します(終了コード 3)。直接つなぐ形には戻しません。システムの設定にだけプロキシがある環境では、`export HTTPS_PROXY=http://ホスト:ポート` のように自分で設定してください。

## 終了コード
| コード | 意味 |
|---|---|
| 0 | 終わった |
| 1 | 終わったが、見つからないログイン名があった(標準エラーと JSON の `missing` に出ます) |
| 2 | 入力やファイルの誤り(ログイン名の形・検索で1人も見つからない・JSON の同じキーの繰り返し・読めないファイル・手で直した JSON の値の誤り・書き出し先のフォルダが無い・書けない など)。書き出し先が複数の時は、全部を先に開いてロックし、全部を開けた時だけ書きます(開く段階の失敗では何も書きません。もう作ってしまった新しいファイルは空のまま残り、名前を表示します)。この道具が同じファイルへ同時に書く時は、後の1つがここで止まります(Unix では flock、Windows では開く時の共有モードで止めます) |
| 3 | API・通信の誤り(回数の上限・検索の結果が不完全だった時を含む)。何も書きません |

上の終了コードは、集める時と描き直す時のものです。`--selftest` は、全部の項目が通れば 0、1つでも落ちれば 1 で終わります。動かせなかった項目も落ちた扱いです。一時フォルダが使えない時や、シンボリックリンク・ハードリンクを作れない時(一部の FAT・exFAT のボリューム)、名前付きパイプを作れない時、ファイルをロックできない時(`flock` が失敗する時。一部のネットワークのボリューム)がそうです。落ちた項目があっても最後まで走り、一時フォルダも消します。その時は `TMPDIR`(Windows は `TEMP` より先に見る `TMP`)を作れる場所に向けてください。

## 安全のための作り
- 名前・説明文・題は HTML のエスケープをします。ページには厳しい Content-Security-Policy(スクリプトも外の画像も無し)を付け、リンクは `github.com` だけです
- ログイン名は、ASCII の英字・数字・1個ずつのハイフン(1〜39文字・英字か数字で始まり、ハイフンで終わらない。ふつうのアカウントの GitHub の決まり)、リポジトリ名は英字・数字・`.`・`_`・`-` かを確かめます。手で直した JSON から描く時も同じです。アンダースコアの入ったログイン名(Enterprise Managed Users の名前など)には対応しません。名簿や JSON にあれば終了コード 2 で止まり、検索結果にあれば除きます
- 新しい出力ファイルは排他的に作ります。その間に同じ名前のファイルが現れても置き換えません(終了コード 2 で止まるので、もう一度実行してください)。書き込みが途中で失敗しても何も消さず、不完全かもしれないファイルの名前を表示します。既にあるファイルは、Linux と macOS では権限・所有者・ACL・ハードリンクが変わらないよう、その中身を書き換えます(set-uid などの特別なビットは、OS がファイルを書く時に外します)。Windows でも同じくその場で書き換え(「数え方」の共有モードを参照)、Unix でファイルロックが効かない場所では、既にあるファイルは書き換えず終了コード 2 で止まります(「数え方」を参照)(先に文字をバイトにするので、文字の誤りで古いファイルが壊れることはありませんが、書き換えの途中でディスクの誤りが起きると、短いファイルが残ることがあります)。書き出し先がシンボリックリンク・フォルダ・ふつうのファイルでない物(名前付きパイプ・デバイス)なら書かず、フォルダも作りません。途中のフォルダは OS が解く通りにたどります(`リンク/..` も)。複数のファイルを書く時は、失敗より前の物はもう書かれています

## できないこと
- スターは常に動きます。数字はページに書いた時刻の物です
- `--search` の結果は GitHub の利用者検索しだいです(location は各人が自由に書く欄です)
- 非公開のリポジトリ、ほかのアカウントが持つリポジトリのスターは数えません
- Markdown の出力では、題・表示名・リポジトリの説明文に書かれた URL やメールアドレスが、表示する側でリンクになることがあります(HTML のページではただの文字です)
- 他人の順位表を公開する時は、公開の情報だけを使い、外してほしいという声には応じてください。集める時、この道具が呼ぶのは公開のエンドポイントだけです(プロフィールの答えに入りうる物は「数え方」を参照)。`--from-json` は JSON ファイルに書いてある通りに出します(手で直された値も)。数字の出どころは確かめないので、その時の出力は「保存したファイルから」と書きます(下を参照)
- Windows 版は作者が Windows では動かしていません。上に書いた共有モードのロック・ファイルの同一性の突き合わせ・その場での書き換えは、Microsoft の資料に沿って書いた物で、Windows ではまだ何も確かめていません。リリースの仕組みは、Windows のファイルを組む前に Windows の機械で `cargo test` を流す設定ですが、まだ1度も動いていません(最初のタグで初めて動き、その結果でこの文を書き直します)。動いても、2つ目のプロセスに対する共有モード・ACL・`\\?\` のようなパスの試験はありません。1回ずつ実行してください
- Windows では、出力ファイルを共有せずに開いたままのプログラム(一部のエディタ、ウイルス検査の一瞬など)があると、この実行は終了コード 2 で止まります。閉じてからもう一度実行してください
- 出どころの書き方:集めた時は、JSON に `"source": "GitHub REST API (public data)"`、HTML に「Source: GitHub REST API」と書きます(Markdown には出どころの行がありません)。`--from-json` で保存したファイル(手で値を直したかもしれない物)を描く時は、JSON の `source` は「saved JSON file, re-rendered by star_rank --from-json (values not checked against GitHub)」、HTML は「Source: a saved JSON file, re-rendered (the values are not checked against GitHub)」、Markdown には「Re-rendered from a saved JSON file (the values are not checked against GitHub).」の1文が付きます。この文も数字を確かめる物ではありません。値を直す人は文も直せます
- ファイルのロックが効かない場所(一部のネットワークドライブ・コンテナの共有フォルダなど)では、既にある出力ファイルは終了コード 2 で断り、新しいファイル名にだけ書けます。それでも1回ずつ実行してください。同じ瞬間に別々の新しいファイルを書く2回の実行は、互いに調整されません

## どう確かめたか
`--selftest` の141項目は、この道具の前の Python 版の自己検査を1項目ずつ移した物です(1項目、ロックの無い所での名前の付け替えは、下に挙げた最後の違いに合わせて変えました。全部通ります。偽の GitHub を使い、本物には繋ぎません)。同じ入力を両方の版に通す比べも行いました(516件:偽の GitHub での集計・`--search`・`--prev`・名簿・出力ファイル・オプション・手で直した/壊れた JSON)。このうち509件は終了コード・書かれたファイル・メッセージが同じで、7件は意図した違いです(下に挙げる違い。その7件は、違うことだけを確かめ、細かい中身までは照合していません)。メッセージは、プログラム名と、使い方の文の折り返し・空白だけそろえて比べました(空白の正規化は、使い方の文を比べる所だけに使っています)。`--from-json` の実行では、「保存したファイルから」と書いた文(下に挙げます)だけを Python 版の文に戻してから比べ、ほかは変えていません。Python 版と違う所:
- UTF-8 でないファイル名やオプションは、終了コード 2 で止まります(別の名前として読むことはしません)。
- 空の文字で渡したファイル名(`--json ""`・未設定のシェル変数など)は、終了コード 2 で止まります。Python 版は「渡していない」扱いにして、その出力を黙って省きました。
- 旧名と新名の両方が名簿にあるアカウントは、あとで読んだほう(今の名前が入っている)で1回だけ数えます。Python 版は先に読んだほうを残しました。
- JSON データの整数で128ビットに収まらない物(約39桁)は、整数でない数として読みます。数が要る所(`stars` など)では断り、ほかの項目では無視します。`--from-json` で読むファイルのどこかに孤立サロゲート(`"\ud800"`)があると終了コード 2 で止まります(Python 版はその文字を書く時に止まります)。`--prev` のファイルでは、Python 版と同じく無視します。
- `--from-json` で読む保存 JSON の日時は、年が半角数字でなければなりません。年が全角数字(たとえば `２０２６-01-02T03:04:05Z`)だと、この版は読めず終了コード 2 で止まります(Python 版は読めます)。Python 版から移すときは、年を半角に直してください。
- プログラムに組み込んだ認証局の一覧を信頼します(「トークンと回数の上限」を参照)。
- 待ち時間の20秒は、本文まで含めた1回の要求の上限です。Python 版は接続上の1回の待ちごとに20秒だったので、少しずつ届く答えには、より長く待てました。
- 保存した JSON を描き直す時(`--from-json`)は、どの出力にも「保存したファイルから」と書きます。Python 版は、集めた時と同じ「GitHub REST API」の文を書きました。その時の Markdown には1文が増えます。
- 2つの出力が別の名前で実は同じファイル(ハードリンク・同じ場所の別の書き方)なら、何も書く前に終了コード 2 で止まります。
- Windows では、既にある出力ファイルを、ほかの書き手を締め出す共有モードで開いて、その場で書き換えます(Python 版には Windows のそのようなロックはありません)。Windows 版はリリースの仕組みで作られますが、作者は Windows では動かしていません。
- Unix でファイルロックが効かない場所では、既にある出力ファイルを名前の付け替えで置き換えません(Python 版は置き換えます)。この版は何も書かず終了コード 2 で止まります。

## 速さ
1台の計算機(Apple M1 Max・macOS・Python 版は Python 3.10.7・この版は release ビルド)で測りました。500アカウント(各5リポジトリ)の JSON を `--from-json` で JSON・HTML・Markdown に書き出す時間は、Python 版が160〜172ミリ秒、この版が14〜27ミリ秒でした(15回ずつ3組の中央値。どの回も終了コード 0。その時の計算機の負荷は測っていません)。起動から終了までの時間なので、Python 版には Python の起動も含まれます。GitHub の応答時間は含みません(ネットワークを使う実際の実行の所要時間は測っていません)。

## License
MIT(`LICENSE` を参照)。
