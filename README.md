# Device Hub

Razer Huntsman Mini（キーボード）と HyperX Pulsefire Haste Wireless（マウス）を 1 つの画面で管理する Windows アプリ。Rust + egui 製。

- キーボード: ライティング効果（単色・呼吸・スペクトラム・ウェーブ・消灯）、明るさ
- ゲームモード（Fn + U）: 画面から切り替え。ゲームモード中に無効にするキーを選べる（Alt+Tab、Alt+F4、Ctrl+Esc、Caps Lock、任意のキー）。Windows キーはキーボード自身が無効にする
- マウス: バッテリー、DPI プロファイル ×5、ポーリングレート、リフトオフ距離、LED 色（本体に保存）
- タスクトレイ: マウスの充電量を数字と残量バー（緑/黄/赤、充電中は青）で表示。10 秒ごとに更新
  - × で閉じてもトレイに残る。左クリックで画面を開く、右クリックで「開く / 終了」
  - 二重起動しない。起動中にもう一度開くと、起動中の方のウィンドウが表示される
- 残量通知: 設定した残量（5〜50%、既定 20%）以下になると Windows の通知で知らせる。1 回の低下につき 1 回だけ
- 自動起動: サイドバー下の「Windows 起動時に開始」で `HKCU\...\Run` に登録（`--minimized` 付きでトレイのみ起動）

## ビルド

```
cargo build --release
```

`target/release/device_hub.exe` を実行します。

## プロトコル

- Razer: 90 バイトの HID feature report（OpenRazer 準拠、transaction id 0x1F）
- HyperX: 64 バイトの HID output/input report（[okms/haste-control](https://github.com/okms/haste-control) の解析資料を参照）

Razer Synapse の Chroma が動いていると、キーボードのライティングは上書きされることがあります。
