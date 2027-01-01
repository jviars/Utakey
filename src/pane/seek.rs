//! Looking for a setting by what you would call it. What is typed above the
//! sections leaves only what fits, out of all of them at once, and that works
//! right where it was found.

use super::Tab;
use crate::i18n::say;

/// What people call something that has another name here: by its label, by the
/// heading it is under, or by its section.
const ALSO_EN: &[(&str, &str)] = &[
    ("Language", "words translation japanese english system interface"),
    ("Hide the top bar while playing", "focus toolbar header distraction"),
    ("Fill the screen", "full fullscreen window maximise"),
    ("Names beside the icons at the side", "sidebar menu navigation"),
    ("Keep the screen awake", "sleep dim display screensaver turn off"),
    ("Less motion", "reduce animation animations transitions accessibility still"),
    ("Graphics", "performance quality fps frame rate slow lag stutter smooth"),
    ("What Home shows", "library start page parts hide"),
    ("What the player shows", "toolbar header buttons parts hide"),
    ("How to practise", "mode wait learn grade score lesson"),
    ("You play", "hands hand separate"),
    ("Speed", "tempo bpm slow fast slower faster rate"),
    ("Key", "transpose pitch semitone semitones scale higher lower"),
    ("Loop", "repeat section passage bars measures again"),
    ("Begin slowly and speed up", "trainer tempo gradually"),
    ("Start over after this many mistakes", "errors wrong restart"),
    ("Bookmarks", "marks moments remember"),
    ("Timing", "offset latency delay lag calibrate calibration sync bluetooth wireless late early"),
    ("Theme", "dark light mode night colour appearance system automatic"),
    ("Page", "background colour"),
    ("Here and now", "accent highlight colour"),
    ("Sheet music", "score notation staff staves"),
    ("Shape", "notes bars slanted"),
    ("Finish", "notes style"),
    ("Hand colours", "left right notes"),
    ("Written on the notes", "labels names letters solfege do re mi fingers fingering numbers"),
    ("Suggest fingers", "fingering finger numbers hints automatic"),
    ("Written on the keys", "labels names letters stickers"),
    ("How fast they fall", "note speed scroll zoom size length"),
    ("Paler when quiet", "loudness velocity dynamics volume"),
    ("Lines between the bars", "grid measures"),
    ("Lines between the octaves", "grid vertical"),
    ("When a note is played", "effects sparks particles animation"),
    ("Wallpaper", "background picture image photo"),
    ("In the air", "weather effects rain snow mist"),
    ("Darkness", "dim brightness wallpaper"),
    ("Volume", "loud quiet louder mute"),
    ("Tone, warm to bright", "equaliser eq treble bass timbre"),
    ("Play quiet pieces louder", "normalise volume loudness"),
    ("Piano", "sound instrument soundfont sf2 sample midi keyboard device connect usb bluetooth"),
    ("Play through", "midi out output digital piano usb bluetooth external device speaker sound"),
    ("More pianos", "download sound instrument soundfont grand upright"),
    ("Reverb", "echo room hall church space ambience"),
    ("Cover mode", "human humanise natural expression expressive feeling rubato swing realistic beautiful performance"),
    ("Follow a half-pressed pedal", "sustain damper half pedalling"),
    ("Strings that ring along", "resonance sympathetic hum"),
    ("Soft pedal makes notes rounder", "una corda felt mellow warm"),
    ("Pause before the reverb", "delay predelay echo"),
    ("Width of the reverb", "stereo wide mono echo"),
    ("Bass taken out of the reverb", "muddy mud low echo"),
    ("Advanced", "expert details fine more"),
    ("Pedals", "sustain damper"),
    ("My pedal is the wrong way round", "invert reverse polarity"),
    ("Metronome", "click beat tick time"),
    ("Count a bar in before the music", "lead countdown count"),
    ("Hands you hear", "mute silence left right"),
    ("Play with the typing keys", "computer keyboard qwerty letters"),
    ("Touch", "velocity sensitivity curve"),
    ("Pedals, knobs and buttons", "controller cc midi map assign learn"),
    ("Light up the keys on", "led lights lighted guide"),
    ("Keyboard", "midi"),
    ("Shortcuts", "keys hotkeys keyboard commands"),
    ("Your data", "files folder storage export import"),
    ("Back up", "save copy export move restore import computer"),
    ("Start over", "reset default defaults factory original"),
    ("About", "version credits licence thanks copyright who made"),
];

/// The same for Japanese. The rows are in the order of the English ones and
/// keyed by the English source label, so another language is a list of its
/// own rather than a translation of English search habits.
const ALSO_JA: &[(&str, &str)] = &[
    ("Language", "言語 ことば 日本語 英語 システム 画面 インターフェース"),
    ("Hide the top bar while playing", "隠す 集中 ツールバー ヘッダー 上 演奏中"),
    ("Fill the screen", "全画面 フルスクリーン 最大化 ウィンドウ 画面いっぱい"),
    ("Names beside the icons at the side", "サイドバー メニュー ナビゲーション 名前 横 アイコン"),
    ("Keep the screen awake", "スリープ 画面 暗くなる スクリーンセーバー 消える 消えない"),
    ("Less motion", "動き アニメーション 減らす 切り替え アクセシビリティ 静止 少ない"),
    ("Graphics", "グラフィック 性能 品質 fps フレームレート 重い カクつき なめらか"),
    ("What Home shows", "ホーム ライブラリ 最初 ページ 表示 隠す"),
    ("What the player shows", "プレーヤー ツールバー ヘッダー ボタン 表示 隠す"),
    ("How to practise", "練習 モード 待つ 学ぶ 採点 スコア レッスン"),
    ("You play", "手 片手 両手 左手 右手 分ける"),
    ("Speed", "速度 テンポ bpm 遅い 速い 遅く 速く"),
    ("Key", "移調 キー 音高 半音 音階 高い 低い 上げる 下げる"),
    ("Loop", "繰り返し ループ 部分 小節 もう一度 練習"),
    ("Begin slowly and speed up", "トレーナー 少しずつ だんだん テンポ 速くなる"),
    ("Start over after this many mistakes", "間違い ミス 最初から やり直す 回数"),
    ("Bookmarks", "ブックマーク 印 場面 覚える しおり"),
    ("Timing", "タイミング オフセット 遅延 レイテンシー 調整 同期 bluetooth 無線 遅い 早い"),
    ("Theme", "テーマ ダーク ライト モード 夜 色 外観 システム 自動"),
    ("Page", "背景 色 ページ 紙"),
    ("Here and now", "アクセント 強調 色 今 ここ"),
    ("Sheet music", "楽譜 五線 譜面 スコア 音符"),
    ("Shape", "音符 形 バー 斜め まっすぐ"),
    ("Finish", "音符 仕上げ スタイル 見た目"),
    ("Hand colours", "左手 右手 音符 色 カラー"),
    ("Written on the notes", "ラベル 音名 文字 ソルフェージュ ドレミ 指番号 運指 数字"),
    ("Suggest fingers", "運指 指 番号 ヒント 自動 提案"),
    ("Written on the keys", "ラベル 音名 文字 シール 鍵盤"),
    ("How fast they fall", "速度 速さ 落下 スクロール ズーム 大きさ 長さ"),
    ("Paler when quiet", "強弱 ベロシティ 音量 弱い 淡く 静か"),
    ("Lines between the bars", "小節線 グリッド 小節 線"),
    ("Lines between the octaves", "オクターブ 線 グリッド 縦"),
    ("When a note is played", "効果 エフェクト 火花 粒子 アニメーション 弾く"),
    ("Wallpaper", "壁紙 背景 画像 写真"),
    ("In the air", "天気 効果 雨 雪 霧 空気"),
    ("Darkness", "暗さ 明るさ 壁紙 薄暗い"),
    ("Volume", "音量 大きい 小さい 消音 ミュート"),
    ("Tone, warm to bright", "音色 温かい 明るい イコライザー 高音 低音"),
    ("Play quiet pieces louder", "音量 正規化 ノーマライズ 小さい 大きく 静かな曲"),
    ("Piano", "ピアノ 音 楽器 サウンドフォント sf2 音源 midi キーボード 接続 usb bluetooth"),
    ("Play through", "midi 出力 デジタルピアノ usb bluetooth 外部 デバイス スピーカー 音"),
    ("More pianos", "ダウンロード 音 楽器 サウンドフォント グランド アップライト 追加"),
    ("Reverb", "残響 リバーブ 部屋 ホール 教会 空間 エコー"),
    ("Cover mode", "人間らしい 自然 表現 表情 感情 ルバート スイング リアル 美しい 演奏 カバー"),
    ("Follow a half-pressed pedal", "サステイン ダンパー ハーフペダル 半分 ペダル"),
    ("Strings that ring along", "共鳴 弦 響く ハム レゾナンス"),
    ("Soft pedal makes notes rounder", "ソフトペダル ウナコルダ フェルト 柔らかい 温かい まるい"),
    ("Pause before the reverb", "遅延 プリディレイ エコー 残響 前"),
    ("Width of the reverb", "ステレオ 広い モノラル エコー 残響 幅"),
    ("Bass taken out of the reverb", "低音 濁り エコー 残響 ベース"),
    ("Advanced", "詳細 上級 微調整 その他 高度"),
    ("Pedals", "ペダル サステイン ダンパー"),
    ("My pedal is the wrong way round", "反転 逆 極性 ペダル 逆さま"),
    ("Metronome", "メトロノーム クリック 拍 時間 刻む"),
    ("Count a bar in before the music", "カウント 小節 拍 前 数える 始まる"),
    ("Hands you hear", "聞こえる 手 消す ミュート 左手 右手"),
    ("Play with the typing keys", "コンピュータ キーボード タイプ 文字 qwerty"),
    ("Touch", "タッチ 強弱 感度 カーブ ベロシティ"),
    ("Pedals, knobs and buttons", "コントローラー cc midi 割り当て 学習 ペダル ノブ ボタン"),
    ("Light up the keys on", "led 光る 鍵盤 ガイド ライト"),
    ("Keyboard", "キーボード midi 入力"),
    ("Shortcuts", "ショートカット キー ホットキー キーボード コマンド"),
    ("Your data", "データ ファイル フォルダー 保存場所 書き出し 読み込み"),
    ("Back up", "バックアップ 保存 コピー 書き出し 移動 復元 読み込み コンピュータ"),
    ("Start over", "リセット 初期設定 初期化 出荷時 元に戻す"),
    ("About", "バージョン クレジット ライセンス 謝辞 著作権 作者 について"),
];

fn also() -> &'static [(&'static str, &'static str)] {
    match crate::i18n::current() {
        crate::i18n::Language::Japanese => ALSO_JA,
        crate::i18n::Language::English | crate::i18n::Language::Pseudo => ALSO_EN,
    }
}

/// two ways to spell the same
const SPELT: [(&str, &str); 8] =
    [("colour", "color"), ("grey", "gray"), ("centre", "center"), ("practise", "practice"), ("licence", "license"), ("equaliser", "equalizer"), ("normalise", "normalize"), ("humanise", "humanize")];

/// A text in small letters and without accents, to look for things in. An accent
/// may be a letter of its own: that is how a Mac writes the names of files.
pub fn plain(text: &str) -> String {
    crate::i18n::search_fold(text)
}

/// the words of a text made plain, each in every way it is spelled
fn words(text: &str) -> Vec<String> {
    let text = plain(text);
    let mut all = Vec::new();
    for word in text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()) {
        for (here, there) in SPELT {
            if word.contains(here) {
                all.push(word.replace(here, there));
            } else if word.contains(there) {
                all.push(word.replace(there, here));
            }
        }
        all.push(word.to_string());
    }
    all
}

/// what has to be named before something that was found
#[derive(Default, PartialEq, Debug)]
pub struct Names {
    pub section: Option<Tab>,
    pub heading: Option<String>,
}

#[derive(Default)]
pub struct Seek {
    /// each has to begin a word of what is found; none while nothing is sought
    wanted: Vec<String>,
    /// the section being gone through, and the heading in it
    section: Option<Tab>,
    heading: String,
    /// what of these has been written already
    named: (bool, bool),
    /// the last thing was one that fits, so that a remark on it belongs here
    pub near: bool,
    pub found: usize,
    /// the section whose name was clicked
    pub go: Option<Tab>,
}

impl Seek {
    pub fn of(text: &str) -> Self {
        // only as it was typed: what is looked through has every spelling
        let wanted = text.split_whitespace().filter_map(|word| words(word).pop()).collect();
        Seek { wanted, ..Default::default() }
    }

    pub fn is_on(&self) -> bool {
        !self.wanted.is_empty()
    }

    /// what comes next belongs to this section
    pub fn enter(&mut self, section: Tab) {
        (self.section, self.named, self.near) = (Some(section), (false, false), false);
        self.heading.clear();
    }

    /// and to this group of it
    pub fn under(&mut self, heading: &str) {
        self.heading = heading.into();
        (self.named.1, self.near) = (false, false);
    }

    /// Is something with these names, hints and choices what is looked for? If
    /// so, gives what has to be written above it.
    pub fn look(&mut self, what: &[&str]) -> Option<Names> {
        self.near = self.fits(what);
        if !self.near {
            return None;
        }
        self.found += 1;
        let (section, heading) = std::mem::replace(&mut self.named, (true, true));
        Some(Names { section: self.section.filter(|_| !section), heading: (!heading && !self.heading.is_empty()).then(|| self.heading.clone()) })
    }

    fn fits(&self, what: &[&str]) -> bool {
        let section = self.section.map_or("", Tab::name);
        let mut there = Vec::new();
        for text in [section, &self.heading].iter().chain(what) {
            there.extend(words(text));
            there.extend(also().iter().filter(|(name, _)| *name == *text || say(name) == *text).flat_map(|(_, also)| words(also)));
        }
        self.wanted.iter().all(|wanted| there.iter().any(|word| word.starts_with(wanted)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn finds(typed: &str, section: Tab, heading: &str, what: &[&str]) -> bool {
        let mut seek = Seek::of(typed);
        seek.enter(section);
        seek.under(heading);
        seek.look(what).is_some()
    }

    #[test]
    fn accents_make_no_difference_however_they_are_written() {
        assert_eq!([plain("Élégie für Zoë"), plain("E\u{301}le\u{301}gie fu\u{308}r Zoe\u{308}")], ["elegie fur zoe", "elegie fur zoe"]);
    }

    #[test]
    fn a_setting_is_found_by_what_people_call_it() {
        for typed in ["tempo", "BPM", "spee", "slower"] {
            assert!(finds(typed, Tab::Practice, "", &["Speed"]), "{typed}");
        }
        assert!(finds("dark mode", Tab::Look, "Theme", &["Theme", "Light", "Dark"]));
        assert!(finds("transpose", Tab::Practice, "", &["Key"]));
        assert!(!finds("tempo", Tab::Sound, "", &["Volume"]));
        // the section and the heading count as well, and every word has to fit
        assert!(finds("sound volume", Tab::Sound, "", &["Volume"]));
        assert!(finds("reverb church", Tab::Sound, "Reverb", &["The piano stands in", "Church"]));
        assert!(!finds("volume church", Tab::Sound, "", &["Volume"]));
    }

    #[test]
    fn it_does_not_matter_how_it_is_spelled() {
        for typed in ["colour", "color", "colou", "COLOR"] {
            assert!(finds(typed, Tab::Look, "", &["Hand colours"]), "{typed}");
        }
        assert!(finds("license", Tab::About, "", &["Licence"]) && finds("practise", Tab::Practice, "", &["x"]));
        assert!(finds("fur elise", Tab::Look, "", &["Für Elise"]));
    }

    #[test]
    fn names_are_written_once_and_only_over_what_fits() {
        let mut seek = Seek::of("rain");
        seek.enter(Tab::Look);
        seek.under("Falling notes");
        assert_eq!(seek.look(&["Shape"]), None);
        seek.under("Wallpaper");
        assert_eq!(seek.look(&["In the air", "Rain"]), Some(Names { section: Some(Tab::Look), heading: Some("Wallpaper".into()) }));
        assert_eq!(seek.look(&["Rain again"]), Some(Names::default()));
        // a remark belongs to what was found right before it
        assert!(seek.near);
        assert!(seek.look(&["Blur"]).is_none());
        assert!(!seek.near);
        seek.enter(Tab::Sound);
        assert_eq!(seek.look(&["Rain"]), Some(Names { section: Some(Tab::Sound), heading: None }));
        assert_eq!(seek.found, 3);
    }

    #[test]
    fn nothing_is_sought_until_there_is_a_word() {
        assert!(!Seek::of("  ").is_on() && !Seek::of("…").is_on() && Seek::of("a").is_on());
    }

    #[test]
    fn each_language_has_the_same_settings_in_the_same_order() {
        assert_eq!(ALSO_EN.len(), ALSO_JA.len());
        for (english, japanese) in ALSO_EN.iter().zip(ALSO_JA) {
            assert_eq!(english.0, japanese.0);
            assert!(japanese.1.split_whitespace().count() > 1, "{} has too few Japanese search words", japanese.0);
        }
    }
}
