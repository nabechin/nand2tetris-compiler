# Rust Jack compiler

Jack 言語を nand2tetris の VM コードへコンパイルする Rust 製コンパイラです。

## 実行

```sh
cargo build --release
./target/release/rcompiler path/to/Main.jack
./target/release/rcompiler path/to/JackDirectory
```

入力と同じ場所に `.vm` を生成します。既存の同名ファイルは上書きします。
ディレクトリを指定すると直下の `.jack` を名前順に処理します。
引数を省略するとカレントディレクトリを処理します。

## テスト

```sh
cargo test --locked
```

字句解析、VM 出力、構文解析、CLI の正常系・異常系を検証します。
テスト入力と期待 VM は Rust のテストコード内に記述し、`.jack`・`.vm` ファイルは管理対象に含めていません。

## ベンチマーク資料

`benchmarks/` に Go 版との比較結果、全測定サンプル、再測定スクリプトがあります。
RSS はヒープだけではなくプロセスの最大常駐メモリです。
生成 VM が同一であることも確認して測定しています。

再測定スクリプトは、元の nand2tetris ワークスペースの
`projects/11/rcompiler` にこのプロジェクトを置く構成を前提とします。
別途、隣接する Go 版 `projects/11/compiler` と
`projects/11/Seven`・`projects/11/Pong` の Jack 入力が必要です。
Go 版のソースと過去の Git 履歴は、このリポジトリには含めていません。

```sh
python3 benchmarks/benchmark.py --runs 21 --warmups 3 \
  --go-mode no-xml-buffered --output-prefix no_xml_buffered
```
