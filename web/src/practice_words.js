// Curated 500 high-frequency everyday Taiwanese words (2-4 characters) for
// `/practice.html`, ranked by weighted corpus frequency from
// `dictionary/shared/data/word_unigrams.tsv` and `dictionary/output/dictionary.csv`
// (default-ON non-variant sources: MOE Kautian main and default `dev`
// supplement). Relative phonetic bucket frequencies match the corpus
// (weighted 2-4 char syllable distribution) while covering all initials,
// common vowel clusters, common nasalized finals, codas, and packed
// `-n`/`-ng` finals >= 3 times. Readings are NFC-normalized; spaced TPS
// matches `engine/phonetics/src/api.rs` `tl_display_to_tps`.

/** @typedef {import("../types/shared.d.ts").PracticeWord} PracticeWord */

/** @type {readonly PracticeWord[]} */
export const PRACTICE_WORDS = [
  {
    hanji: "因為",
    readings: [{ tl: "in-uī", poj: "in-ūi", tps: "ㄧㄣ ㄨㄧ˫" }],
  },
  {
    hanji: "台灣",
    readings: [{ tl: "tâi-uân", poj: "tâi-oân", tps: "ㄉㄞˊ ㄨㄢˊ" }],
  },
  {
    hanji: "已經",
    readings: [{ tl: "í-king", poj: "í-keng", tps: "ㄧˋ ㄍㄧㄥ" }],
  },
  {
    hanji: "親像",
    readings: [
      { tl: "tshin-tshiūnn", poj: "chhin-chhiūⁿ", tps: "ㄑㄧㄣ ㄑㄧㆫ˫" },
    ],
  },
  {
    hanji: "所以",
    readings: [{ tl: "sóo-í", poj: "só͘-í", tps: "ㄙㆦˋ ㄧˋ" }],
  },
  {
    hanji: "家己",
    readings: [
      { tl: "ka-kī", poj: "ka-kī", tps: "ㄍㄚ ㄍㄧ˫" },
      { tl: "ka-tī", poj: "ka-tī", tps: "ㄍㄚ ㄉㄧ˫" },
      { tl: "kai-kī", poj: "kai-kī", tps: "ㄍㄞ ㄍㄧ˫" },
    ],
  },
  {
    hanji: "教會",
    readings: [{ tl: "kàu-huē", poj: "kàu-hōe", tps: "ㄍㄠ˪ ㄏㄨㆤ˫" }],
  },
  {
    hanji: "所在",
    readings: [{ tl: "sóo-tsāi", poj: "só͘-chāi", tps: "ㄙㆦˋ ㄗㄞ˫" }],
  },
  {
    hanji: "囡仔",
    readings: [
      { tl: "gín--á", poj: "gín--á", tps: "ㆣㄧㄣˋ ˙ㄚˋ" },
      { tl: "gín-á", poj: "gín-á", tps: "ㆣㄧㄣˋ ㄚˋ" },
    ],
  },
  {
    hanji: "台語",
    readings: [
      { tl: "tâi-gí", poj: "tâi-gí", tps: "ㄉㄞˊ ㆣㄧˋ" },
      { tl: "tâi-gú", poj: "tâi-gú", tps: "ㄉㄞˊ ㆣㄨˋ" },
      { tl: "tâi-gír", poj: "tâi-gír", tps: "ㄉㄞˊ ㆣㆨˋ" },
    ],
  },
  {
    hanji: "毋過",
    readings: [{ tl: "m̄-koh", poj: "m̄-koh", tps: "ㆬ˫ ㄍㄛㆷ" }],
  },
  {
    hanji: "代誌",
    readings: [{ tl: "tāi-tsì", poj: "tāi-chì", tps: "ㄉㄞ˫ ㄐㄧ˪" }],
  },
  {
    hanji: "歡喜",
    readings: [{ tl: "huann-hí", poj: "hoaⁿ-hí", tps: "ㄏㄨㆩ ㄏㄧˋ" }],
  },
  {
    hanji: "了後",
    readings: [{ tl: "liáu-āu", poj: "liáu-āu", tps: "ㄌㄧㄠˋ ㄠ˫" }],
  },
  {
    hanji: "會當",
    readings: [
      { tl: "ē-tàng", poj: "ē-tàng", tps: "ㆤ˫ ㄉㄤ˪" },
      { tl: "ě-tàng", poj: "ě-tàng", tps: "ㆤˇ ㄉㄤ˪" },
    ],
  },
  {
    hanji: "按呢",
    readings: [
      { tl: "án-ne", poj: "án-ne", tps: "ㄢˋ ㄋㆤ" },
      { tl: "án-ni", poj: "án-ni", tps: "ㄢˋ ㄋㄧ" },
    ],
  },
  {
    hanji: "一个",
    readings: [
      { tl: "tsi̍t-ê", poj: "chi̍t-ê", tps: "ㄐㄧㆵ̇ ㆤˊ" },
      { tl: "it-ê", poj: "it-ê", tps: "ㄧㆵ ㆤˊ" },
    ],
  },
  {
    hanji: "毋通",
    readings: [{ tl: "m̄-thang", poj: "m̄-thang", tps: "ㆬ˫ ㄊㄤ" }],
  },
  {
    hanji: "知影",
    readings: [{ tl: "tsai-iánn", poj: "chai-iáⁿ", tps: "ㄗㄞ ㄧㆩˋ" }],
  },
  {
    hanji: "為著",
    readings: [{ tl: "uī-tio̍h", poj: "ūi-tio̍h", tps: "ㄨㄧ˫ ㄉㄧㄛㆷ̇" }],
  },
  {
    hanji: "學生",
    readings: [{ tl: "ha̍k-sing", poj: "ha̍k-seng", tps: "ㄏㄚㆻ̇ ㄒㄧㄥ" }],
  },
  {
    hanji: "雖然",
    readings: [
      { tl: "sui-jiân", poj: "sui-jiân", tps: "ㄙㄨㄧ ㆢㄧㄢˊ" },
      { tl: "sui-liân", poj: "sui-liân", tps: "ㄙㄨㄧ ㄌㄧㄢˊ" },
    ],
  },
  {
    hanji: "開始",
    readings: [{ tl: "khai-sí", poj: "khai-sí", tps: "ㄎㄞ ㄒㄧˋ" }],
  },
  {
    hanji: "實在",
    readings: [{ tl: "si̍t-tsāi", poj: "si̍t-chāi", tps: "ㄒㄧㆵ̇ ㄗㄞ˫" }],
  },
  {
    hanji: "生活",
    readings: [{ tl: "sing-ua̍h", poj: "seng-oa̍h", tps: "ㄒㄧㄥ ㄨㄚㆷ̇" }],
  },
  {
    hanji: "看見",
    readings: [{ tl: "khuànn-kìnn", poj: "khòaⁿ-kìⁿ", tps: "ㄎㄨㆩ˪ ㄍㆪ˪" }],
  },
  {
    hanji: "民眾",
    readings: [{ tl: "bîn-tsiòng", poj: "bîn-chiòng", tps: "ㆠㄧㄣˊ ㄐㄧㆲ˪" }],
  },
  {
    hanji: "社會",
    readings: [{ tl: "siā-huē", poj: "siā-hōe", tps: "ㄒㄧㄚ˫ ㄏㄨㆤ˫" }],
  },
  {
    hanji: "若是",
    readings: [{ tl: "nā-sī", poj: "nā-sī", tps: "ㄋㄚ˫ ㄒㄧ˫" }],
  },
  {
    hanji: "起來",
    readings: [{ tl: "khí-lâi", poj: "khí-lâi", tps: "ㄎㄧˋ ㄌㄞˊ" }],
  },
  {
    hanji: "出來",
    readings: [{ tl: "tshut-lâi", poj: "chhut-lâi", tps: "ㄘㄨㆵ ㄌㄞˊ" }],
  },
  {
    hanji: "感覺",
    readings: [{ tl: "kám-kak", poj: "kám-kak", tps: "ㄍㆰˋ ㄍㄚㆻ" }],
  },
  {
    hanji: "今仔日",
    readings: [{ tl: "kin-á-ji̍t", poj: "kin-á-ji̍t", tps: "ㄍㄧㄣ ㄚˋ ㆢㄧㆵ̇" }],
  },
  {
    hanji: "心內",
    readings: [{ tl: "sim-lāi", poj: "sim-lāi", tps: "ㄒㄧㆬ ㄌㄞ˫" }],
  },
  {
    hanji: "世界",
    readings: [{ tl: "sè-kài", poj: "sè-kài", tps: "ㄙㆤ˪ ㄍㄞ˪" }],
  },
  {
    hanji: "朋友",
    readings: [{ tl: "pîng-iú", poj: "pêng-iú", tps: "ㄅㄧㄥˊ ㄧㄨˋ" }],
  },
  {
    hanji: "離開",
    readings: [{ tl: "lī-khui", poj: "lī-khui", tps: "ㄌㄧ˫ ㄎㄨㄧ" }],
  },
  {
    hanji: "時間",
    readings: [{ tl: "sî-kan", poj: "sî-kan", tps: "ㄒㄧˊ ㄍㄢ" }],
  },
  {
    hanji: "文化",
    readings: [{ tl: "bûn-huà", poj: "bûn-hòa", tps: "ㆠㄨㄣˊ ㄏㄨㄚ˪" }],
  },
  {
    hanji: "一直",
    readings: [{ tl: "it-ti̍t", poj: "it-ti̍t", tps: "ㄧㆵ ㄉㄧㆵ̇" }],
  },
  {
    hanji: "這馬",
    readings: [{ tl: "tsit-má", poj: "chit-má", tps: "ㄐㄧㆵ ㄇㄚˋ" }],
  },
  {
    hanji: "真正",
    readings: [{ tl: "tsin-tsiànn", poj: "chin-chiàⁿ", tps: "ㄐㄧㄣ ㄐㄧㆩ˪" }],
  },
  {
    hanji: "道理",
    readings: [{ tl: "tō-lí", poj: "tō-lí", tps: "ㄉㄛ˫ ㄌㄧˋ" }],
  },
  {
    hanji: "後來",
    readings: [
      { tl: "āu-lâi", poj: "āu-lâi", tps: "ㄠ˫ ㄌㄞˊ" },
      { tl: "āu--lâi", poj: "āu--lâi", tps: "ㄠ˫ ˙ㄌㄞˊ" },
    ],
  },
  {
    hanji: "表示",
    readings: [{ tl: "piáu-sī", poj: "piáu-sī", tps: "ㄅㄧㄠˋ ㄒㄧ˫" }],
  },
  {
    hanji: "世間",
    readings: [{ tl: "sè-kan", poj: "sè-kan", tps: "ㄙㆤ˪ ㄍㄢ" }],
  },
  {
    hanji: "學校",
    readings: [{ tl: "ha̍k-hāu", poj: "ha̍k-hāu", tps: "ㄏㄚㆻ̇ ㄏㄠ˫" }],
  },
  {
    hanji: "轉來",
    readings: [{ tl: "tńg--lâi", poj: "tńg--lâi", tps: "ㄉㆭˋ ˙ㄌㄞˊ" }],
  },
  {
    hanji: "禮拜",
    readings: [{ tl: "lé-pài", poj: "lé-pài", tps: "ㄌㆤˋ ㄅㄞ˪" }],
  },
  {
    hanji: "向望",
    readings: [{ tl: "ǹg-bāng", poj: "ǹg-bāng", tps: "ㆭ˪ ㆠㄤ˫" }],
  },
  {
    hanji: "老師",
    readings: [
      { tl: "lāu-su", poj: "lāu-su", tps: "ㄌㄠ˫ ㄙㄨ" },
      { tl: "lǎu-sir", poj: "lǎu-sir", tps: "ㄌㄠˇ ㄙㆨ" },
    ],
  },
  {
    hanji: "問題",
    readings: [{ tl: "būn-tê", poj: "būn-tê", tps: "ㆠㄨㄣ˫ ㄉㆤˊ" }],
  },
  {
    hanji: "時陣",
    readings: [
      { tl: "sî-tsūn", poj: "sî-chūn", tps: "ㄒㄧˊ ㄗㄨㄣ˫" },
      { tl: "sî-sūn", poj: "sî-sūn", tps: "ㄒㄧˊ ㄙㄨㄣ˫" },
      { tl: "sî-tsǔn", poj: "sî-chǔn", tps: "ㄒㄧˊ ㄗㄨㄣˇ" },
    ],
  },
  {
    hanji: "運動",
    readings: [{ tl: "ūn-tōng", poj: "ūn-tōng", tps: "ㄨㄣ˫ ㄉㆲ˫" }],
  },
  {
    hanji: "只有",
    readings: [{ tl: "tsí-ū", poj: "chí-ū", tps: "ㄐㄧˋ ㄨ˫" }],
  },
  {
    hanji: "第一",
    readings: [
      { tl: "tē-it", poj: "tē-it", tps: "ㄉㆤ˫ ㄧㆵ" },
      { tl: "tuē-it", poj: "tōe-it", tps: "ㄉㄨㆤ˫ ㄧㆵ" },
    ],
  },
  {
    hanji: "政府",
    readings: [{ tl: "tsìng-hú", poj: "chèng-hú", tps: "ㄐㄧㄥ˪ ㄏㄨˋ" }],
  },
  {
    hanji: "可能",
    readings: [{ tl: "khó-lîng", poj: "khó-lêng", tps: "ㄎㄛˋ ㄌㄧㄥˊ" }],
  },
  {
    hanji: "語言",
    readings: [{ tl: "gí-giân", poj: "gí-giân", tps: "ㆣㄧˋ ㆣㄧㄢˊ" }],
  },
  {
    hanji: "永遠",
    readings: [{ tl: "íng-uán", poj: "éng-oán", tps: "ㄧㄥˋ ㄨㄢˋ" }],
  },
  {
    hanji: "逐家",
    readings: [{ tl: "ta̍k-ke", poj: "ta̍k-ke", tps: "ㄉㄚㆻ̇ ㄍㆤ" }],
  },
  {
    hanji: "過去",
    readings: [
      { tl: "kuè-khì", poj: "kòe-khì", tps: "ㄍㄨㆤ˪ ㄎㄧ˪" },
      { tl: "kè-khì", poj: "kè-khì", tps: "ㄍㆤ˪ ㄎㄧ˪" },
    ],
  },
  {
    hanji: "內底",
    readings: [{ tl: "lāi-té", poj: "lāi-té", tps: "ㄌㄞ˫ ㄉㆤˋ" }],
  },
  {
    hanji: "想欲",
    readings: [{ tl: "siūnn-beh", poj: "siūⁿ-beh", tps: "ㄒㄧㆫ˫ ㆠㆤㆷ" }],
  },
  {
    hanji: "心肝",
    readings: [{ tl: "sim-kuann", poj: "sim-koaⁿ", tps: "ㄒㄧㆬ ㄍㄨㆩ" }],
  },
  {
    hanji: "的確",
    readings: [{ tl: "tik-khak", poj: "tek-khak", tps: "ㄉㄧㆻ ㄎㄚㆻ" }],
  },
  {
    hanji: "仝款",
    readings: [{ tl: "kāng-khuán", poj: "kāng-khoán", tps: "ㄍㄤ˫ ㄎㄨㄢˋ" }],
  },
  {
    hanji: "繼續",
    readings: [{ tl: "kè-sio̍k", poj: "kè-sio̍k", tps: "ㄍㆤ˪ ㄒㄧㆦㆻ̇" }],
  },
  {
    hanji: "高雄",
    readings: [{ tl: "ko-hiông", poj: "ko-hiông", tps: "ㄍㄛ ㄏㄧㆲˊ" }],
  },
  {
    hanji: "目屎",
    readings: [{ tl: "ba̍k-sái", poj: "ba̍k-sái", tps: "ㆠㄚㆻ̇ ㄙㄞˋ" }],
  },
  {
    hanji: "會使",
    readings: [
      { tl: "ē-sái", poj: "ē-sái", tps: "ㆤ˫ ㄙㄞˋ" },
      { tl: "ē-saih", poj: "ē-saih", tps: "ㆤ˫ ㄙㄞㆷ" },
      { tl: "ě-sái", poj: "ě-sái", tps: "ㆤˇ ㄙㄞˋ" },
    ],
  },
  {
    hanji: "做伙",
    readings: [
      { tl: "tsò-hué", poj: "chò-hóe", tps: "ㄗㄛ˪ ㄏㄨㆤˋ" },
      { tl: "tsuè-hé", poj: "chòe-hé", tps: "ㄗㄨㆤ˪ ㄏㆤˋ" },
    ],
  },
  {
    hanji: "中間",
    readings: [{ tl: "tiong-kan", poj: "tiong-kan", tps: "ㄉㄧㆲ ㄍㄢ" }],
  },
  {
    hanji: "幾若",
    readings: [{ tl: "kuí-nā", poj: "kúi-nā", tps: "ㄍㄨㄧˋ ㄋㄚ˫" }],
  },
  {
    hanji: "一下",
    readings: [{ tl: "tsi̍t-ē", poj: "chi̍t-ē", tps: "ㄐㄧㆵ̇ ㆤ˫" }],
  },
  {
    hanji: "但是",
    readings: [{ tl: "tān-sī", poj: "tān-sī", tps: "ㄉㄢ˫ ㄒㄧ˫" }],
  },
  {
    hanji: "艱苦",
    readings: [{ tl: "kan-khóo", poj: "kan-khó͘", tps: "ㄍㄢ ㄎㆦˋ" }],
  },
  {
    hanji: "另外",
    readings: [{ tl: "līng-guā", poj: "lēng-gōa", tps: "ㄌㄧㄥ˫ ㆣㄨㄚ˫" }],
  },
  {
    hanji: "兄弟",
    readings: [
      { tl: "hiann-tī", poj: "hiaⁿ-tī", tps: "ㄏㄧㆩ ㄉㄧ˫" },
      { tl: "hiann-tǐ", poj: "hiaⁿ-tǐ", tps: "ㄏㄧㆩ ㄉㄧˇ" },
    ],
  },
  {
    hanji: "歷史",
    readings: [{ tl: "li̍k-sú", poj: "le̍k-sú", tps: "ㄌㄧㆻ̇ ㄙㄨˋ" }],
  },
  {
    hanji: "今年",
    readings: [{ tl: "kin-nî", poj: "kin-nî", tps: "ㄍㄧㄣ ㄋㄧˊ" }],
  },
  {
    hanji: "發生",
    readings: [{ tl: "huat-sing", poj: "hoat-seng", tps: "ㄏㄨㄚㆵ ㄒㄧㄥ" }],
  },
  {
    hanji: "希望",
    readings: [{ tl: "hi-bāng", poj: "hi-bāng", tps: "ㄏㄧ ㆠㄤ˫" }],
  },
  {
    hanji: "內面",
    readings: [{ tl: "lāi-bīn", poj: "lāi-bīn", tps: "ㄌㄞ˫ ㆠㄧㄣ˫" }],
  },
  {
    hanji: "阿母",
    readings: [
      { tl: "a-bú", poj: "a-bú", tps: "ㄚ ㆠㄨˋ" },
      { tl: "a-bó", poj: "a-bó", tps: "ㄚ ㆠㄛˋ" },
      { tl: "a-bór", poj: "a-bór", tps: "ㄚ ㆠㄜˋ" },
    ],
  },
  {
    hanji: "教育",
    readings: [{ tl: "kàu-io̍k", poj: "kàu-io̍k", tps: "ㄍㄠ˪ ㄧㆦㆻ̇" }],
  },
  {
    hanji: "老母",
    readings: [
      { tl: "lāu-bú", poj: "lāu-bú", tps: "ㄌㄠ˫ ㆠㄨˋ" },
      { tl: "lāu-bó", poj: "lāu-bó", tps: "ㄌㄠ˫ ㆠㄛˋ" },
      { tl: "lāu-bór", poj: "lāu-bór", tps: "ㄌㄠ˫ ㆠㄜˋ" },
      { tl: "lǎu-bú", poj: "lǎu-bú", tps: "ㄌㄠˇ ㆠㄨˋ" },
    ],
  },
  {
    hanji: "別人",
    readings: [{ tl: "pa̍t-lâng", poj: "pa̍t-lâng", tps: "ㄅㄚㆵ̇ ㄌㄤˊ" }],
  },
  {
    hanji: "一定",
    readings: [{ tl: "it-tīng", poj: "it-tēng", tps: "ㄧㆵ ㄉㄧㄥ˫" }],
  },
  {
    hanji: "意思",
    readings: [{ tl: "ì-sù", poj: "ì-sù", tps: "ㄧ˪ ㄙㄨ˪" }],
  },
  {
    hanji: "應該",
    readings: [{ tl: "ing-kai", poj: "eng-kai", tps: "ㄧㄥ ㄍㄞ" }],
  },
  {
    hanji: "轉去",
    readings: [{ tl: "tńg--khì", poj: "tńg--khì", tps: "ㄉㆭˋ ˙ㄎㄧ˪" }],
  },
  {
    hanji: "時代",
    readings: [{ tl: "sî-tāi", poj: "sî-tāi", tps: "ㄒㄧˊ ㄉㄞ˫" }],
  },
  {
    hanji: "關係",
    readings: [{ tl: "kuan-hē", poj: "koan-hē", tps: "ㄍㄨㄢ ㄏㆤ˫" }],
  },
  {
    hanji: "一切",
    readings: [{ tl: "it-tshè", poj: "it-chhè", tps: "ㄧㆵ ㄘㆤ˪" }],
  },
  {
    hanji: "感謝",
    readings: [{ tl: "kám-siā", poj: "kám-siā", tps: "ㄍㆰˋ ㄒㄧㄚ˫" }],
  },
  {
    hanji: "機會",
    readings: [{ tl: "ki-huē", poj: "ki-hōe", tps: "ㄍㄧ ㄏㄨㆤ˫" }],
  },
  {
    hanji: "了解",
    readings: [{ tl: "liáu-kái", poj: "liáu-kái", tps: "ㄌㄧㄠˋ ㄍㄞˋ" }],
  },
  {
    hanji: "聽見",
    readings: [{ tl: "thiann--kìnn", poj: "thiaⁿ--kìⁿ", tps: "ㄊㄧㆩ ˙ㄍㆪ˪" }],
  },
  {
    hanji: "經過",
    readings: [{ tl: "king-kuè", poj: "keng-kòe", tps: "ㄍㄧㄥ ㄍㄨㆤ˪" }],
  },
  {
    hanji: "人生",
    readings: [
      { tl: "jîn-sing", poj: "jîn-seng", tps: "ㆢㄧㄣˊ ㄒㄧㄥ" },
      { tl: "lîn-sing", poj: "lîn-seng", tps: "ㄌㄧㄣˊ ㄒㄧㄥ" },
    ],
  },
  {
    hanji: "阿媽",
    readings: [{ tl: "a-má", poj: "a-má", tps: "ㄚ ㄇㄚˋ" }],
  },
  {
    hanji: "進前",
    readings: [{ tl: "tsìn-tsîng", poj: "chìn-chêng", tps: "ㄐㄧㄣ˪ ㄐㄧㄥˊ" }],
  },
  {
    hanji: "少年",
    readings: [{ tl: "siàu-liân", poj: "siàu-liân", tps: "ㄒㄧㄠ˪ ㄌㄧㄢˊ" }],
  },
  {
    hanji: "物件",
    readings: [
      { tl: "mi̍h-kiānn", poj: "mi̍h-kiāⁿ", tps: "ㄇㄧㆷ̇ ㄍㄧㆩ˫" },
      { tl: "mn̍gh-kiānn", poj: "mn̍gh-kiāⁿ", tps: "ㄇㆭㆷ̇ ㄍㄧㆩ˫" },
      { tl: "mn̄g-kiānn", poj: "mn̄g-kiāⁿ", tps: "ㄇㆭ˫ ㄍㄧㆩ˫" },
      { tl: "mī-kiānn", poj: "mī-kiāⁿ", tps: "ㄇㄧ˫ ㄍㄧㆩ˫" },
    ],
  },
  {
    hanji: "拄著",
    readings: [{ tl: "tú-tio̍h", poj: "tú-tio̍h", tps: "ㄉㄨˋ ㄉㄧㄛㆷ̇" }],
  },
  {
    hanji: "醫生",
    readings: [{ tl: "i-sing", poj: "i-seng", tps: "ㄧ ㄒㄧㄥ" }],
  },
  {
    hanji: "需要",
    readings: [{ tl: "su-iàu", poj: "su-iàu", tps: "ㄙㄨ ㄧㄠ˪" }],
  },
  {
    hanji: "特別",
    readings: [{ tl: "ti̍k-pia̍t", poj: "te̍k-pia̍t", tps: "ㄉㄧㆻ̇ ㄅㄧㄚㆵ̇" }],
  },
  {
    hanji: "故事",
    readings: [{ tl: "kòo-sū", poj: "kò͘-sū", tps: "ㄍㆦ˪ ㄙㄨ˫" }],
  },
  {
    hanji: "入去",
    readings: [
      { tl: "ji̍p-khì", poj: "ji̍p-khì", tps: "ㆢㄧㆴ̇ ㄎㄧ˪" },
      { tl: "li̍p-khì", poj: "li̍p-khì", tps: "ㄌㄧㆴ̇ ㄎㄧ˪" },
    ],
  },
  {
    hanji: "不止",
    readings: [{ tl: "put-tsí", poj: "put-chí", tps: "ㄅㄨㆵ ㄐㄧˋ" }],
  },
  {
    hanji: "落去",
    readings: [
      { tl: "lo̍h-khì", poj: "lo̍h-khì", tps: "ㄌㄛㆷ̇ ㄎㄧ˪" },
      { tl: "lueh", poj: "loeh", tps: "ㄌㄨㆤㆷ" },
    ],
  },
  {
    hanji: "發現",
    readings: [{ tl: "huat-hiān", poj: "hoat-hiān", tps: "ㄏㄨㄚㆵ ㄏㄧㄢ˫" }],
  },
  {
    hanji: "家庭",
    readings: [{ tl: "ka-tîng", poj: "ka-têng", tps: "ㄍㄚ ㄉㄧㄥˊ" }],
  },
  {
    hanji: "活動",
    readings: [{ tl: "ua̍h-tāng", poj: "oa̍h-tāng", tps: "ㄨㄚㆷ̇ ㄉㄤ˫" }],
  },
  {
    hanji: "查某",
    readings: [{ tl: "tsa-bóo", poj: "cha-bó͘", tps: "ㄗㄚ ㆠㆦˋ" }],
  },
  {
    hanji: "目睭",
    readings: [{ tl: "ba̍k-tsiu", poj: "ba̍k-chiu", tps: "ㆠㄚㆻ̇ ㄐㄧㄨ" }],
  },
  {
    hanji: "要緊",
    readings: [{ tl: "iàu-kín", poj: "iàu-kín", tps: "ㄧㄠ˪ ㄍㄧㄣˋ" }],
  },
  {
    hanji: "講話",
    readings: [{ tl: "kóng-uē", poj: "kóng-ōe", tps: "ㄍㆲˋ ㄨㆤ˫" }],
  },
  {
    hanji: "趕緊",
    readings: [{ tl: "kuánn-kín", poj: "kóaⁿ-kín", tps: "ㄍㄨㆩˋ ㄍㄧㄣˋ" }],
  },
  {
    hanji: "著愛",
    readings: [{ tl: "tio̍h-ài", poj: "tio̍h-ài", tps: "ㄉㄧㄛㆷ̇ ㄞ˪" }],
  },
  {
    hanji: "文學",
    readings: [{ tl: "bûn-ha̍k", poj: "bûn-ha̍k", tps: "ㆠㄨㄣˊ ㄏㄚㆻ̇" }],
  },
  {
    hanji: "法度",
    readings: [{ tl: "huat-tōo", poj: "hoat-tō͘", tps: "ㄏㄨㄚㆵ ㄉㆦ˫" }],
  },
  {
    hanji: "煩惱",
    readings: [{ tl: "huân-ló", poj: "hoân-ló", tps: "ㄏㄨㄢˊ ㄌㄛˋ" }],
  },
  {
    hanji: "精神",
    readings: [{ tl: "tsing-sîn", poj: "cheng-sîn", tps: "ㄐㄧㄥ ㄒㄧㄣˊ" }],
  },
  {
    hanji: "出去",
    readings: [{ tl: "tshut-khì", poj: "chhut-khì", tps: "ㄘㄨㆵ ㄎㄧ˪" }],
  },
  {
    hanji: "無論",
    readings: [{ tl: "bô-lūn", poj: "bô-lūn", tps: "ㆠㄛˊ ㄌㄨㄣ˫" }],
  },
  {
    hanji: "有時",
    readings: [{ tl: "ū-sî", poj: "ū-sî", tps: "ㄨ˫ ㄒㄧˊ" }],
  },
  {
    hanji: "直直",
    readings: [{ tl: "ti̍t-ti̍t", poj: "ti̍t-ti̍t", tps: "ㄉㄧㆵ̇ ㄉㄧㆵ̇" }],
  },
  {
    hanji: "孤單",
    readings: [{ tl: "koo-tuann", poj: "ko͘-toaⁿ", tps: "ㄍㆦ ㄉㄨㆩ" }],
  },
  {
    hanji: "感情",
    readings: [{ tl: "kám-tsîng", poj: "kám-chêng", tps: "ㄍㆰˋ ㄐㄧㄥˊ" }],
  },
  {
    hanji: "定定",
    readings: [{ tl: "tiānn-tiānn", poj: "tiāⁿ-tiāⁿ", tps: "ㄉㄧㆩ˫ ㄉㄧㆩ˫" }],
  },
  {
    hanji: "超過",
    readings: [{ tl: "tshiau-kuè", poj: "chhiau-kòe", tps: "ㄑㄧㄠ ㄍㄨㆤ˪" }],
  },
  {
    hanji: "日子",
    readings: [{ tl: "ji̍t-tsí", poj: "ji̍t-chí", tps: "ㆢㄧㆵ̇ ㄐㄧˋ" }],
  },
  {
    hanji: "利益",
    readings: [{ tl: "lī-ik", poj: "lī-ek", tps: "ㄌㄧ˫ ㄧㆻ" }],
  },
  {
    hanji: "而且",
    readings: [
      { tl: "jî-tshiánn", poj: "jî-chhiáⁿ", tps: "ㆢㄧˊ ㄑㄧㆩˋ" },
      { tl: "lî-tshiánn", poj: "lî-chhiáⁿ", tps: "ㄌㄧˊ ㄑㄧㆩˋ" },
    ],
  },
  {
    hanji: "濟濟",
    readings: [{ tl: "tsuē-tsuē", poj: "chōe-chōe", tps: "ㄗㄨㆤ˫ ㄗㄨㆤ˫" }],
  },
  {
    hanji: "落來",
    readings: [{ tl: "lo̍h-lâi", poj: "lo̍h-lâi", tps: "ㄌㄛㆷ̇ ㄌㄞˊ" }],
  },
  {
    hanji: "認為",
    readings: [
      { tl: "jīn-uî", poj: "jīn-ûi", tps: "ㆢㄧㄣ˫ ㄨㄧˊ" },
      { tl: "līn-uî", poj: "līn-ûi", tps: "ㄌㄧㄣ˫ ㄨㄧˊ" },
    ],
  },
  {
    hanji: "準備",
    readings: [{ tl: "tsún-pī", poj: "chún-pī", tps: "ㄗㄨㄣˋ ㄅㄧ˫" }],
  },
  {
    hanji: "自由",
    readings: [{ tl: "tsū-iû", poj: "chū-iû", tps: "ㄗㄨ˫ ㄧㄨˊ" }],
  },
  {
    hanji: "重要",
    readings: [{ tl: "tiōng-iàu", poj: "tiōng-iàu", tps: "ㄉㄧㆲ˫ ㄧㄠ˪" }],
  },
  {
    hanji: "毋免",
    readings: [{ tl: "m̄-bián", poj: "m̄-bián", tps: "ㆬ˫ ㆠㄧㄢˋ" }],
  },
  {
    hanji: "造成",
    readings: [{ tl: "tsō-sîng", poj: "chō-sêng", tps: "ㄗㄛ˫ ㄒㄧㄥˊ" }],
  },
  {
    hanji: "大學",
    readings: [{ tl: "tāi-ha̍k", poj: "tāi-ha̍k", tps: "ㄉㄞ˫ ㄏㄚㆻ̇" }],
  },
  {
    hanji: "發展",
    readings: [{ tl: "huat-tián", poj: "hoat-tián", tps: "ㄏㄨㄚㆵ ㄉㄧㄢˋ" }],
  },
  {
    hanji: "公司",
    readings: [{ tl: "kong-si", poj: "kong-si", tps: "ㄍㆲ ㄒㄧ" }],
  },
  {
    hanji: "甘願",
    readings: [{ tl: "kam-guān", poj: "kam-goān", tps: "ㄍㆰ ㆣㄨㄢ˫" }],
  },
  {
    hanji: "幫贊",
    readings: [{ tl: "pang-tsān", poj: "pang-chān", tps: "ㄅㄤ ㄗㄢ˫" }],
  },
  {
    hanji: "政治",
    readings: [{ tl: "tsìng-tī", poj: "chèng-tī", tps: "ㄐㄧㄥ˪ ㄉㄧ˫" }],
  },
  {
    hanji: "攏總",
    readings: [{ tl: "lóng-tsóng", poj: "lóng-chóng", tps: "ㄌㆲˋ ㄗㆲˋ" }],
  },
  {
    hanji: "風颱",
    readings: [{ tl: "hong-thai", poj: "hong-thai", tps: "ㄏㆲ ㄊㄞ" }],
  },
  {
    hanji: "工作",
    readings: [{ tl: "kang-tsok", poj: "kang-chok", tps: "ㄍㄤ ㄗㆦㆻ" }],
  },
  {
    hanji: "心情",
    readings: [{ tl: "sim-tsîng", poj: "sim-chêng", tps: "ㄒㄧㆬ ㄐㄧㄥˊ" }],
  },
  {
    hanji: "猶是",
    readings: [{ tl: "iáu-sī", poj: "iáu-sī", tps: "ㄧㄠˋ ㄒㄧ˫" }],
  },
  {
    hanji: "早起",
    readings: [
      { tl: "tsá-khí", poj: "chá-khí", tps: "ㄗㄚˋ ㄎㄧˋ" },
      { tl: "tsái-khí", poj: "chái-khí", tps: "ㄗㄞˋ ㄎㄧˋ" },
    ],
  },
  {
    hanji: "一生",
    readings: [{ tl: "it-sing", poj: "it-seng", tps: "ㄧㆵ ㄒㄧㄥ" }],
  },
  {
    hanji: "毋但",
    readings: [{ tl: "m̄-nā", poj: "m̄-nā", tps: "ㆬ˫ ㄋㄚ˫" }],
  },
  {
    hanji: "遮的",
    readings: [{ tl: "tsia--ê", poj: "chia--ê", tps: "ㄐㄧㄚ ˙ㆤˊ" }],
  },
  {
    hanji: "幸福",
    readings: [{ tl: "hīng-hok", poj: "hēng-hok", tps: "ㄏㄧㄥ˫ ㄏㆦㆻ" }],
  },
  {
    hanji: "以及",
    readings: [{ tl: "í-ki̍p", poj: "í-ki̍p", tps: "ㄧˋ ㄍㄧㆴ̇" }],
  },
  {
    hanji: "成做",
    readings: [{ tl: "tsiânn-tsò", poj: "chiâⁿ-chò", tps: "ㄐㄧㆩˊ ㄗㄛ˪" }],
  },
  {
    hanji: "出世",
    readings: [{ tl: "tshut-sì", poj: "chhut-sì", tps: "ㄘㄨㆵ ㄒㄧ˪" }],
  },
  {
    hanji: "阿公",
    readings: [{ tl: "a-kong", poj: "a-kong", tps: "ㄚ ㄍㆲ" }],
  },
  {
    hanji: "以後",
    readings: [{ tl: "í-āu", poj: "í-āu", tps: "ㄧˋ ㄠ˫" }],
  },
  {
    hanji: "讀冊",
    readings: [{ tl: "tha̍k-tsheh", poj: "tha̍k-chheh", tps: "ㄊㄚㆻ̇ ㄘㆤㆷ" }],
  },
  {
    hanji: "不過",
    readings: [{ tl: "put-kò", poj: "put-kò", tps: "ㄅㄨㆵ ㄍㄛ˪" }],
  },
  {
    hanji: "照顧",
    readings: [{ tl: "tsiàu-kòo", poj: "chiàu-kò͘", tps: "ㄐㄧㄠ˪ ㄍㆦ˪" }],
  },
  {
    hanji: "完全",
    readings: [{ tl: "uân-tsuân", poj: "oân-choân", tps: "ㄨㄢˊ ㄗㄨㄢˊ" }],
  },
  {
    hanji: "甚至",
    readings: [{ tl: "sīm-tsì", poj: "sīm-chì", tps: "ㄒㄧㆬ˫ ㄐㄧ˪" }],
  },
  {
    hanji: "環境",
    readings: [{ tl: "khuân-kíng", poj: "khoân-kéng", tps: "ㄎㄨㄢˊ ㄍㄧㄥˋ" }],
  },
  {
    hanji: "厝內",
    readings: [{ tl: "tshù-lāi", poj: "chhù-lāi", tps: "ㄘㄨ˪ ㄌㄞ˫" }],
  },
  {
    hanji: "愛情",
    readings: [{ tl: "ài-tsîng", poj: "ài-chêng", tps: "ㄞ˪ ㄐㄧㄥˊ" }],
  },
  {
    hanji: "其實",
    readings: [{ tl: "kî-si̍t", poj: "kî-si̍t", tps: "ㄍㄧˊ ㄒㄧㆵ̇" }],
  },
  {
    hanji: "成功",
    readings: [{ tl: "sîng-kong", poj: "sêng-kong", tps: "ㄒㄧㄥˊ ㄍㆲ" }],
  },
  {
    hanji: "拍拚",
    readings: [{ tl: "phah-piànn", poj: "phah-piàⁿ", tps: "ㄆㄚㆷ ㄅㄧㆩ˪" }],
  },
  {
    hanji: "故鄉",
    readings: [{ tl: "kòo-hiong", poj: "kò͘-hiong", tps: "ㄍㆦ˪ ㄏㄧㆲ" }],
  },
  {
    hanji: "不時",
    readings: [{ tl: "put-sî", poj: "put-sî", tps: "ㄅㄨㆵ ㄒㄧˊ" }],
  },
  {
    hanji: "無法度",
    readings: [
      { tl: "bô-huat-tōo", poj: "bô-hoat-tō͘", tps: "ㆠㄛˊ ㄏㄨㄚㆵ ㄉㆦ˫" },
    ],
  },
  {
    hanji: "最後",
    readings: [{ tl: "tsuè-āu", poj: "chòe-āu", tps: "ㄗㄨㆤ˪ ㄠ˫" }],
  },
  {
    hanji: "日頭",
    readings: [{ tl: "ji̍t-thâu", poj: "ji̍t-thâu", tps: "ㆢㄧㆵ̇ ㄊㄠˊ" }],
  },
  {
    hanji: "猶未",
    readings: [{ tl: "iáu-buē", poj: "iáu-bōe", tps: "ㄧㄠˋ ㆠㄨㆤ˫" }],
  },
  {
    hanji: "大聲",
    readings: [{ tl: "tuā-siann", poj: "tōa-siaⁿ", tps: "ㄉㄨㄚ˫ ㄒㄧㆩ" }],
  },
  {
    hanji: "頭家",
    readings: [
      { tl: "thâu-ke", poj: "thâu-ke", tps: "ㄊㄠˊ ㄍㆤ" },
      { tl: "thâu--ke", poj: "thâu--ke", tps: "ㄊㄠˊ ˙ㄍㆤ" },
    ],
  },
  {
    hanji: "白話字",
    readings: [
      { tl: "pe̍h-uē-jī", poj: "pe̍h-ōe-jī", tps: "ㄅㆤㆷ̇ ㄨㆤ˫ ㆢㄧ˫" },
    ],
  },
  {
    hanji: "人客",
    readings: [{ tl: "lâng-kheh", poj: "lâng-kheh", tps: "ㄌㄤˊ ㄎㆤㆷ" }],
  },
  {
    hanji: "台文",
    readings: [{ tl: "tâi-bûn", poj: "tâi-bûn", tps: "ㄉㄞˊ ㆠㄨㄣˊ" }],
  },
  {
    hanji: "昨昏",
    readings: [
      { tl: "tsa-hng", poj: "cha-hng", tps: "ㄗㄚ ㄏㆭ" },
      { tl: "tsa̋ng", poj: "chăng", tps: "ㄗㄤˆ" },
    ],
  },
  {
    hanji: "有影",
    readings: [{ tl: "ū-iánn", poj: "ū-iáⁿ", tps: "ㄨ˫ ㄧㆩˋ" }],
  },
  {
    hanji: "相信",
    readings: [{ tl: "siong-sìn", poj: "siong-sìn", tps: "ㄒㄧㆲ ㄒㄧㄣ˪" }],
  },
  {
    hanji: "身體",
    readings: [{ tl: "sin-thé", poj: "sin-thé", tps: "ㄒㄧㄣ ㄊㆤˋ" }],
  },
  {
    hanji: "注意",
    readings: [{ tl: "tsù-ì", poj: "chù-ì", tps: "ㄗㄨ˪ ㄧ˪" }],
  },
  {
    hanji: "漸漸",
    readings: [
      { tl: "tsiām-tsiām", poj: "chiām-chiām", tps: "ㄐㄧㆰ˫ ㄐㄧㆰ˫" },
    ],
  },
  {
    hanji: "頭前",
    readings: [
      { tl: "thâu-tsîng", poj: "thâu-chêng", tps: "ㄊㄠˊ ㄐㄧㄥˊ" },
      { tl: "thâu-tsâinn", poj: "thâu-châiⁿ", tps: "ㄊㄠˊ ㄗㆮˊ" },
      { tl: "thâu-tsân", poj: "thâu-chân", tps: "ㄊㄠˊ ㄗㄢˊ" },
    ],
  },
  {
    hanji: "福氣",
    readings: [{ tl: "hok-khì", poj: "hok-khì", tps: "ㄏㆦㆻ ㄎㄧ˪" }],
  },
  {
    hanji: "其中",
    readings: [{ tl: "kî-tiong", poj: "kî-tiong", tps: "ㄍㄧˊ ㄉㄧㆲ" }],
  },
  {
    hanji: "致到",
    readings: [{ tl: "tì-kàu", poj: "tì-kàu", tps: "ㄉㄧ˪ ㄍㄠ˪" }],
  },
  {
    hanji: "天頂",
    readings: [{ tl: "thinn-tíng", poj: "thiⁿ-téng", tps: "ㄊㆪ ㄉㄧㄥˋ" }],
  },
  {
    hanji: "差不多",
    readings: [
      { tl: "tsha-put-to", poj: "chha-put-to", tps: "ㄘㄚ ㄅㄨㆵ ㄉㄛ" },
      { tl: "tsha̋u", poj: "chhău", tps: "ㄘㄠˆ" },
      { tl: "tsha̋u-to", poj: "chhău-to", tps: "ㄘㄠˆ ㄉㄛ" },
    ],
  },
  {
    hanji: "體制",
    readings: [{ tl: "thé-tsè", poj: "thé-chè", tps: "ㄊㆤˋ ㄗㆤ˪" }],
  },
  {
    hanji: "隨時",
    readings: [{ tl: "suî-sî", poj: "sûi-sî", tps: "ㄙㄨㄧˊ ㄒㄧˊ" }],
  },
  {
    hanji: "來去",
    readings: [
      { tl: "lâi-khì", poj: "lâi-khì", tps: "ㄌㄞˊ ㄎㄧ˪" },
      { tl: "laih", poj: "laih", tps: "ㄌㄞㆷ" },
      { tl: "la̋i", poj: "lăi", tps: "ㄌㄞˆ" },
    ],
  },
  {
    hanji: "大漢",
    readings: [{ tl: "tuā-hàn", poj: "tōa-hàn", tps: "ㄉㄨㄚ˫ ㄏㄢ˪" }],
  },
  {
    hanji: "安慰",
    readings: [{ tl: "an-uì", poj: "an-ùi", tps: "ㄢ ㄨㄧ˪" }],
  },
  {
    hanji: "舊年",
    readings: [{ tl: "kū-nî", poj: "kū-nî", tps: "ㄍㄨ˫ ㄋㄧˊ" }],
  },
  {
    hanji: "以前",
    readings: [{ tl: "í-tsîng", poj: "í-chêng", tps: "ㄧˋ ㄐㄧㄥˊ" }],
  },
  {
    hanji: "傷心",
    readings: [{ tl: "siong-sim", poj: "siong-sim", tps: "ㄒㄧㆲ ㄒㄧㆬ" }],
  },
  {
    hanji: "會曉",
    readings: [
      { tl: "ē-hiáu", poj: "ē-hiáu", tps: "ㆤ˫ ㄏㄧㄠˋ" },
      { tl: "ē-hiáng", poj: "ē-hiáng", tps: "ㆤ˫ ㄏㄧㄤˋ" },
      { tl: "ě-hiáu", poj: "ě-hiáu", tps: "ㆤˇ ㄏㄧㄠˋ" },
    ],
  },
  {
    hanji: "接受",
    readings: [{ tl: "tsiap-siū", poj: "chiap-siū", tps: "ㄐㄧㄚㆴ ㄒㄧㄨ˫" }],
  },
  {
    hanji: "經濟",
    readings: [{ tl: "king-tsè", poj: "keng-chè", tps: "ㄍㄧㄥ ㄗㆤ˪" }],
  },
  {
    hanji: "恬恬",
    readings: [{ tl: "tiām-tiām", poj: "tiām-tiām", tps: "ㄉㄧㆰ˫ ㄉㄧㆰ˫" }],
  },
  {
    hanji: "下晡",
    readings: [
      { tl: "ē-poo", poj: "ē-po͘", tps: "ㆤ˫ ㄅㆦ" },
      { tl: "e-poo", poj: "e-po͘", tps: "ㆤ ㄅㆦ" },
      { tl: "enn-poo", poj: "eⁿ-po͘", tps: "ㆥ ㄅㆦ" },
    ],
  },
  {
    hanji: "最近",
    readings: [{ tl: "tsuè-kīn", poj: "chòe-kīn", tps: "ㄗㄨㆤ˪ ㄍㄧㄣ˫" }],
  },
  {
    hanji: "頂面",
    readings: [{ tl: "tíng-bīn", poj: "téng-bīn", tps: "ㄉㄧㄥˋ ㆠㄧㄣ˫" }],
  },
  {
    hanji: "原來",
    readings: [{ tl: "guân-lâi", poj: "goân-lâi", tps: "ㆣㄨㄢˊ ㄌㄞˊ" }],
  },
  {
    hanji: "其他",
    readings: [{ tl: "kî-thann", poj: "kî-thaⁿ", tps: "ㄍㄧˊ ㄊㆩ" }],
  },
  {
    hanji: "雖罔",
    readings: [{ tl: "sui-bóng", poj: "sui-bóng", tps: "ㄙㄨㄧ ㆠㆲˋ" }],
  },
  {
    hanji: "關心",
    readings: [{ tl: "kuan-sim", poj: "koan-sim", tps: "ㄍㄨㄢ ㄒㄧㆬ" }],
  },
  {
    hanji: "簡單",
    readings: [{ tl: "kán-tan", poj: "kán-tan", tps: "ㄍㄢˋ ㄉㄢ" }],
  },
  {
    hanji: "強調",
    readings: [{ tl: "kiông-tiāu", poj: "kiông-tiāu", tps: "ㄍㄧㆲˊ ㄉㄧㄠ˫" }],
  },
  {
    hanji: "佗位",
    readings: [
      { tl: "tó-uī", poj: "tó-ūi", tps: "ㄉㄛˋ ㄨㄧ˫" },
      { tl: "toh-uī", poj: "toh-ūi", tps: "ㄉㄛㆷ ㄨㄧ˫" },
      { tl: "tueh", poj: "toeh", tps: "ㄉㄨㆤㆷ" },
      { tl: "tuē", poj: "tōe", tps: "ㄉㄨㆤ˫" },
      { tl: "tór-uī", poj: "tór-ūi", tps: "ㄉㄜˋ ㄨㄧ˫" },
    ],
  },
  {
    hanji: "支持",
    readings: [{ tl: "tsi-tshî", poj: "chi-chhî", tps: "ㄐㄧ ㄑㄧˊ" }],
  },
  {
    hanji: "遮爾",
    readings: [{ tl: "tsiah-nī", poj: "chiah-nī", tps: "ㄐㄧㄚㆷ ㄋㄧ˫" }],
  },
  {
    hanji: "工課",
    readings: [{ tl: "khang-khuè", poj: "khang-khòe", tps: "ㄎㄤ ㄎㄨㆤ˪" }],
  },
  {
    hanji: "趣味",
    readings: [{ tl: "tshù-bī", poj: "chhù-bī", tps: "ㄘㄨ˪ ㆠㄧ˫" }],
  },
  {
    hanji: "古早",
    readings: [{ tl: "kóo-tsá", poj: "kó͘-chá", tps: "ㄍㆦˋ ㄗㄚˋ" }],
  },
  {
    hanji: "非常",
    readings: [{ tl: "hui-siông", poj: "hui-siông", tps: "ㄏㄨㄧ ㄒㄧㆲˊ" }],
  },
  {
    hanji: "四界",
    readings: [
      { tl: "sì-kè", poj: "sì-kè", tps: "ㄒㄧ˪ ㄍㆤ˪" },
      { tl: "sì-kuè", poj: "sì-kòe", tps: "ㄒㄧ˪ ㄍㄨㆤ˪" },
    ],
  },
  {
    hanji: "方式",
    readings: [{ tl: "hong-sik", poj: "hong-sek", tps: "ㄏㆲ ㄒㄧㆻ" }],
  },
  {
    hanji: "思念",
    readings: [{ tl: "su-liām", poj: "su-liām", tps: "ㄙㄨ ㄌㄧㆰ˫" }],
  },
  {
    hanji: "等待",
    readings: [{ tl: "tán-thāi", poj: "tán-thāi", tps: "ㄉㄢˋ ㄊㄞ˫" }],
  },
  {
    hanji: "想起",
    readings: [{ tl: "siūnn-khí", poj: "siūⁿ-khí", tps: "ㄒㄧㆫ˫ ㄎㄧˋ" }],
  },
  {
    hanji: "受氣",
    readings: [
      { tl: "siū-khì", poj: "siū-khì", tps: "ㄒㄧㄨ˫ ㄎㄧ˪" },
      { tl: "siūnn-khì", poj: "siūⁿ-khì", tps: "ㄒㄧㆫ˫ ㄎㄧ˪" },
      { tl: "siǔnn-khì", poj: "siǔⁿ-khì", tps: "ㄒㄧㆫˇ ㄎㄧ˪" },
    ],
  },
  {
    hanji: "身軀",
    readings: [
      { tl: "sin-khu", poj: "sin-khu", tps: "ㄒㄧㄣ ㄎㄨ" },
      { tl: "sing-khu", poj: "seng-khu", tps: "ㄒㄧㄥ ㄎㄨ" },
      { tl: "hun-su", poj: "hun-su", tps: "ㄏㄨㄣ ㄙㄨ" },
      { tl: "siang-khu", poj: "siang-khu", tps: "ㄒㄧㄤ ㄎㄨ" },
    ],
  },
  {
    hanji: "原住民",
    readings: [
      { tl: "guân-tsū-bîn", poj: "goân-chū-bîn", tps: "ㆣㄨㄢˊ ㄗㄨ˫ ㆠㄧㄣˊ" },
    ],
  },
  {
    hanji: "互相",
    readings: [{ tl: "hōo-siong", poj: "hō͘-siong", tps: "ㄏㆦ˫ ㄒㄧㆲ" }],
  },
  {
    hanji: "面對",
    readings: [{ tl: "bīn-tuì", poj: "bīn-tùi", tps: "ㆠㄧㄣ˫ ㄉㄨㄧ˪" }],
  },
  {
    hanji: "生理",
    readings: [{ tl: "sing-lí", poj: "seng-lí", tps: "ㄒㄧㄥ ㄌㄧˋ" }],
  },
  {
    hanji: "點鐘",
    readings: [{ tl: "tiám-tsing", poj: "tiám-cheng", tps: "ㄉㄧㆰˋ ㄐㄧㄥ" }],
  },
  {
    hanji: "羅馬字",
    readings: [{ tl: "lô-má-jī", poj: "lô-má-jī", tps: "ㄌㄛˊ ㄇㄚˋ ㆢㄧ˫" }],
  },
  {
    hanji: "阿爸",
    readings: [
      { tl: "a-pa", poj: "a-pa", tps: "ㄚ ㄅㄚ" },
      { tl: "a-pah", poj: "a-pah", tps: "ㄚ ㄅㄚㆷ" },
      { tl: "a-pâ", poj: "a-pâ", tps: "ㄚ ㄅㄚˊ" },
    ],
  },
  {
    hanji: "情形",
    readings: [{ tl: "tsîng-hîng", poj: "chêng-hêng", tps: "ㄐㄧㄥˊ ㄏㄧㄥˊ" }],
  },
  {
    hanji: "到今",
    readings: [{ tl: "kàu-tann", poj: "kàu-taⁿ", tps: "ㄍㄠ˪ ㄉㆩ" }],
  },
  {
    hanji: "進步",
    readings: [{ tl: "tsìn-pōo", poj: "chìn-pō͘", tps: "ㄐㄧㄣ˪ ㄅㆦ˫" }],
  },
  {
    hanji: "人民",
    readings: [
      { tl: "jîn-bîn", poj: "jîn-bîn", tps: "ㆢㄧㄣˊ ㆠㄧㄣˊ" },
      { tl: "lîn-bîn", poj: "lîn-bîn", tps: "ㄌㄧㄣˊ ㆠㄧㄣˊ" },
    ],
  },
  {
    hanji: "花蓮",
    readings: [{ tl: "hua-liân", poj: "hoa-liân", tps: "ㄏㄨㄚ ㄌㄧㄢˊ" }],
  },
  {
    hanji: "彰化",
    readings: [
      { tl: "tsiong-huà", poj: "chiong-hòa", tps: "ㄐㄧㆲ ㄏㄨㄚ˪" },
      { tl: "tsiang-huà", poj: "chiang-hòa", tps: "ㄐㄧㄤ ㄏㄨㄚ˪" },
    ],
  },
  {
    hanji: "當然",
    readings: [
      { tl: "tong-jiân", poj: "tong-jiân", tps: "ㄉㆲ ㆢㄧㄢˊ" },
      { tl: "tong-liân", poj: "tong-liân", tps: "ㄉㆲ ㄌㄧㄢˊ" },
    ],
  },
  {
    hanji: "天氣",
    readings: [{ tl: "thinn-khì", poj: "thiⁿ-khì", tps: "ㄊㆪ ㄎㄧ˪" }],
  },
  {
    hanji: "主人",
    readings: [{ tl: "tsú-lâng", poj: "chú-lâng", tps: "ㄗㄨˋ ㄌㄤˊ" }],
  },
  {
    hanji: "腹肚",
    readings: [
      { tl: "pak-tóo", poj: "pak-tó͘", tps: "ㄅㄚㆻ ㄉㆦˋ" },
      { tl: "pat-tóo", poj: "pat-tó͘", tps: "ㄅㄚㆵ ㄉㆦˋ" },
      { tl: "bat-tóo", poj: "bat-tó͘", tps: "ㆠㄚㆵ ㄉㆦˋ" },
    ],
  },
  {
    hanji: "怎樣",
    readings: [{ tl: "tsuánn-iūnn", poj: "chóaⁿ-iūⁿ", tps: "ㄗㄨㆩˋ ㄧㆫ˫" }],
  },
  {
    hanji: "叫做",
    readings: [{ tl: "kiò-tsò", poj: "kiò-chò", tps: "ㄍㄧㄛ˪ ㄗㄛ˪" }],
  },
  {
    hanji: "小弟",
    readings: [{ tl: "sió-tī", poj: "sió-tī", tps: "ㄒㄧㄛˋ ㄉㄧ˫" }],
  },
  {
    hanji: "完成",
    readings: [{ tl: "uân-sîng", poj: "oân-sêng", tps: "ㄨㄢˊ ㄒㄧㄥˊ" }],
  },
  {
    hanji: "竟然",
    readings: [
      { tl: "kìng-jiân", poj: "kèng-jiân", tps: "ㄍㄧㄥ˪ ㆢㄧㄢˊ" },
      { tl: "kìng-liân", poj: "kèng-liân", tps: "ㄍㄧㄥ˪ ㄌㄧㄢˊ" },
    ],
  },
  {
    hanji: "是按怎",
    readings: [
      { tl: "sī-án-tsuánn", poj: "sī-án-chóaⁿ", tps: "ㄒㄧ˫ ㄢˋ ㄗㄨㆩˋ" },
    ],
  },
  {
    hanji: "意義",
    readings: [{ tl: "ì-gī", poj: "ì-gī", tps: "ㄧ˪ ㆣㄧ˫" }],
  },
  {
    hanji: "呼籲",
    readings: [{ tl: "hoo-io̍k", poj: "ho͘-io̍k", tps: "ㄏㆦ ㄧㆦㆻ̇" }],
  },
  {
    hanji: "火車",
    readings: [{ tl: "hué-tshia", poj: "hóe-chhia", tps: "ㄏㄨㆤˋ ㄑㄧㄚ" }],
  },
  {
    hanji: "現場",
    readings: [{ tl: "hiān-tiûnn", poj: "hiān-tiûⁿ", tps: "ㄏㄧㄢ˫ ㄉㄧㆫˊ" }],
  },
  {
    hanji: "病院",
    readings: [
      { tl: "pēnn-īnn", poj: "pēⁿ-īⁿ", tps: "ㄅㆥ˫ ㆪ˫" },
      { tl: "pǐnn-ǐnn", poj: "pǐⁿ-ǐⁿ", tps: "ㄅㆪˇ ㆪˇ" },
    ],
  },
  {
    hanji: "過程",
    readings: [{ tl: "kuè-tîng", poj: "kòe-têng", tps: "ㄍㄨㆤ˪ ㄉㄧㄥˊ" }],
  },
  {
    hanji: "熟似",
    readings: [{ tl: "si̍k-sāi", poj: "se̍k-sāi", tps: "ㄒㄧㆻ̇ ㄙㄞ˫" }],
  },
  {
    hanji: "認真",
    readings: [
      { tl: "jīn-tsin", poj: "jīn-chin", tps: "ㆢㄧㄣ˫ ㄐㄧㄣ" },
      { tl: "līn-tsin", poj: "līn-chin", tps: "ㄌㄧㄣ˫ ㄐㄧㄣ" },
    ],
  },
  {
    hanji: "鬥陣",
    readings: [
      { tl: "tàu-tīn", poj: "tàu-tīn", tps: "ㄉㄠ˪ ㄉㄧㄣ˫" },
      { tl: "tàu-tǐn", poj: "tàu-tǐn", tps: "ㄉㄠ˪ ㄉㄧㄣˇ" },
    ],
  },
  {
    hanji: "厝邊",
    readings: [{ tl: "tshù-pinn", poj: "chhù-piⁿ", tps: "ㄘㄨ˪ ㄅㆪ" }],
  },
  {
    hanji: "等等",
    readings: [{ tl: "tíng-tíng", poj: "téng-téng", tps: "ㄉㄧㄥˋ ㄉㄧㄥˋ" }],
  },
  {
    hanji: "查某囝",
    readings: [
      { tl: "tsa-bóo-kiánn", poj: "cha-bó͘-kiáⁿ", tps: "ㄗㄚ ㆠㆦˋ ㄍㄧㆩˋ" },
      { tl: "tsa̋-kiánn", poj: "chă-kiáⁿ", tps: "ㄗㄚˆ ㄍㄧㆩˋ" },
      { tl: "tsa̋u-kiánn", poj: "chău-kiáⁿ", tps: "ㄗㄠˆ ㄍㄧㆩˋ" },
      { tl: "tsőo-kiánn", poj: "chŏ͘-kiáⁿ", tps: "ㄗㆦˆ ㄍㄧㆩˋ" },
    ],
  },
  {
    hanji: "民主",
    readings: [{ tl: "bîn-tsú", poj: "bîn-chú", tps: "ㆠㄧㄣˊ ㄗㄨˋ" }],
  },
  {
    hanji: "歇睏",
    readings: [
      { tl: "hioh-khùn", poj: "hioh-khùn", tps: "ㄏㄧㄛㆷ ㄎㄨㄣ˪" },
      { tl: "heh-khùn", poj: "heh-khùn", tps: "ㄏㆤㆷ ㄎㄨㄣ˪" },
      { tl: "hiorh-khùn", poj: "hiorh-khùn", tps: "ㄏㄧㄜㆷ ㄎㄨㄣ˪" },
    ],
  },
  {
    hanji: "只是",
    readings: [{ tl: "tsí-sī", poj: "chí-sī", tps: "ㄐㄧˋ ㄒㄧ˫" }],
  },
  {
    hanji: "呵咾",
    readings: [
      { tl: "o-ló", poj: "o-ló", tps: "ㄛ ㄌㄛˋ" },
      { tl: "or-lór", poj: "or-lór", tps: "ㄜ ㄌㄜˋ" },
    ],
  },
  {
    hanji: "小姐",
    readings: [
      { tl: "sió-tsiá", poj: "sió-chiá", tps: "ㄒㄧㄛˋ ㄐㄧㄚˋ" },
      { tl: "sia̋u-tsê", poj: "siău-chê", tps: "ㄒㄧㄠˆ ㄗㆤˊ" },
    ],
  },
  {
    hanji: "危險",
    readings: [{ tl: "guî-hiám", poj: "gûi-hiám", tps: "ㆣㄨㄧˊ ㄏㄧㆰˋ" }],
  },
  {
    hanji: "外口",
    readings: [{ tl: "guā-kháu", poj: "gōa-kháu", tps: "ㆣㄨㄚ˫ ㄎㄠˋ" }],
  },
  {
    hanji: "利用",
    readings: [{ tl: "lī-iōng", poj: "lī-iōng", tps: "ㄌㄧ˫ ㄧㆲ˫" }],
  },
  {
    hanji: "老爸",
    readings: [
      { tl: "lāu-pē", poj: "lāu-pē", tps: "ㄌㄠ˫ ㄅㆤ˫" },
      { tl: "lǎu-pě", poj: "lǎu-pě", tps: "ㄌㄠˇ ㄅㆤˇ" },
    ],
  },
  {
    hanji: "民族",
    readings: [{ tl: "bîn-tso̍k", poj: "bîn-cho̍k", tps: "ㆠㄧㄣˊ ㄗㆦㆻ̇" }],
  },
  {
    hanji: "講起",
    readings: [{ tl: "kóng-khí", poj: "kóng-khí", tps: "ㄍㆲˋ ㄎㄧˋ" }],
  },
  {
    hanji: "忽然",
    readings: [
      { tl: "hut-jiân", poj: "hut-jiân", tps: "ㄏㄨㆵ ㆢㄧㄢˊ" },
      { tl: "hut-liân", poj: "hut-liân", tps: "ㄏㄨㆵ ㄌㄧㄢˊ" },
    ],
  },
  {
    hanji: "獨立",
    readings: [{ tl: "to̍k-li̍p", poj: "to̍k-li̍p", tps: "ㄉㆦㆻ̇ ㄌㄧㆴ̇" }],
  },
  {
    hanji: "這陣",
    readings: [{ tl: "tsit tsūn", poj: "chit chūn", tps: "ㄐㄧㆵ ㄗㄨㄣ˫" }],
  },
  {
    hanji: "電話",
    readings: [{ tl: "tiān-uē", poj: "tiān-ōe", tps: "ㄉㄧㄢ˫ ㄨㆤ˫" }],
  },
  {
    hanji: "針對",
    readings: [{ tl: "tsiam-tuì", poj: "chiam-tùi", tps: "ㄐㄧㆰ ㄉㄨㄧ˪" }],
  },
  {
    hanji: "地方",
    readings: [{ tl: "tē-hng", poj: "tē-hng", tps: "ㄉㆤ˫ ㄏㆭ" }],
  },
  {
    hanji: "怨嘆",
    readings: [{ tl: "uàn-thàn", poj: "oàn-thàn", tps: "ㄨㄢ˪ ㄊㄢ˪" }],
  },
  {
    hanji: "作品",
    readings: [{ tl: "tsok-phín", poj: "chok-phín", tps: "ㄗㆦㆻ ㄆㄧㄣˋ" }],
  },
  {
    hanji: "變成",
    readings: [{ tl: "piàn-sîng", poj: "piàn-sêng", tps: "ㄅㄧㄢ˪ ㄒㄧㄥˊ" }],
  },
  {
    hanji: "出門",
    readings: [{ tl: "tshut-mn̂g", poj: "chhut-mn̂g", tps: "ㄘㄨㆵ ㄇㆭˊ" }],
  },
  {
    hanji: "一時",
    readings: [{ tl: "tsi̍t-sî", poj: "chi̍t-sî", tps: "ㄐㄧㆵ̇ ㄒㄧˊ" }],
  },
  {
    hanji: "變做",
    readings: [{ tl: "piàn-tsò", poj: "piàn-chò", tps: "ㄅㄧㄢ˪ ㄗㄛ˪" }],
  },
  {
    hanji: "逐工",
    readings: [{ tl: "ta̍k-kang", poj: "ta̍k-kang", tps: "ㄉㄚㆻ̇ ㄍㄤ" }],
  },
  {
    hanji: "祝福",
    readings: [{ tl: "tsiok-hok", poj: "chiok-hok", tps: "ㄐㄧㆦㆻ ㄏㆦㆻ" }],
  },
  {
    hanji: "外國",
    readings: [{ tl: "guā-kok", poj: "gōa-kok", tps: "ㆣㄨㄚ˫ ㄍㆦㆻ" }],
  },
  {
    hanji: "絕對",
    readings: [{ tl: "tsua̍t-tuì", poj: "choa̍t-tùi", tps: "ㄗㄨㄚㆵ̇ ㄉㄨㄧ˪" }],
  },
  {
    hanji: "毋甘",
    readings: [{ tl: "m̄-kam", poj: "m̄-kam", tps: "ㆬ˫ ㄍㆰ" }],
  },
  {
    hanji: "毋著",
    readings: [{ tl: "m̄-tio̍h", poj: "m̄-tio̍h", tps: "ㆬ˫ ㄉㄧㄛㆷ̇" }],
  },
  {
    hanji: "遐爾",
    readings: [{ tl: "hiah-nī", poj: "hiah-nī", tps: "ㄏㄧㄚㆷ ㄋㄧ˫" }],
  },
  {
    hanji: "堅持",
    readings: [{ tl: "kian-tshî", poj: "kian-chhî", tps: "ㄍㄧㄢ ㄑㄧˊ" }],
  },
  {
    hanji: "姑娘",
    readings: [{ tl: "koo-niû", poj: "ko͘-niû", tps: "ㄍㆦ ㄋㄧㄨˊ" }],
  },
  {
    hanji: "市場",
    readings: [{ tl: "tshī-tiûnn", poj: "chhī-tiûⁿ", tps: "ㄑㄧ˫ ㄉㄧㆫˊ" }],
  },
  {
    hanji: "毋管",
    readings: [{ tl: "m̄-kuán", poj: "m̄-koán", tps: "ㆬ˫ ㄍㄨㄢˋ" }],
  },
  {
    hanji: "入來",
    readings: [
      { tl: "ji̍p-lâi", poj: "ji̍p-lâi", tps: "ㆢㄧㆴ̇ ㄌㄞˊ" },
      { tl: "li̍p-lâi", poj: "li̍p-lâi", tps: "ㄌㄧㆴ̇ ㄌㄞˊ" },
    ],
  },
  {
    hanji: "聽候",
    readings: [{ tl: "thìng-hāu", poj: "thèng-hāu", tps: "ㄊㄧㄥ˪ ㄏㄠ˫" }],
  },
  {
    hanji: "比賽",
    readings: [{ tl: "pí-sài", poj: "pí-sài", tps: "ㄅㄧˋ ㄙㄞ˪" }],
  },
  {
    hanji: "解決",
    readings: [{ tl: "kái-kuat", poj: "kái-koat", tps: "ㄍㄞˋ ㄍㄨㄚㆵ" }],
  },
  {
    hanji: "批評",
    readings: [{ tl: "phue-phîng", poj: "phoe-phêng", tps: "ㄆㄨㆤ ㄆㄧㄥˊ" }],
  },
  {
    hanji: "安排",
    readings: [{ tl: "an-pâi", poj: "an-pâi", tps: "ㄢ ㄅㄞˊ" }],
  },
  {
    hanji: "思考",
    readings: [{ tl: "su-khó", poj: "su-khó", tps: "ㄙㄨ ㄎㄛˋ" }],
  },
  {
    hanji: "原本",
    readings: [{ tl: "guân-pún", poj: "goân-pún", tps: "ㆣㄨㄢˊ ㄅㄨㄣˋ" }],
  },
  {
    hanji: "台語文",
    readings: [
      { tl: "tâi-gí-bûn", poj: "tâi-gí-bûn", tps: "ㄉㄞˊ ㆣㄧˋ ㆠㄨㄣˊ" },
      { tl: "tâi-gú-bûn", poj: "tâi-gú-bûn", tps: "ㄉㄞˊ ㆣㄨˋ ㆠㄨㄣˊ" },
      { tl: "tâi-gír-bûn", poj: "tâi-gír-bûn", tps: "ㄉㄞˊ ㆣㆨˋ ㆠㄨㄣˊ" },
    ],
  },
  {
    hanji: "動物",
    readings: [{ tl: "tōng-bu̍t", poj: "tōng-bu̍t", tps: "ㄉㆲ˫ ㆠㄨㆵ̇" }],
  },
  {
    hanji: "族群",
    readings: [{ tl: "tso̍k-kûn", poj: "cho̍k-kûn", tps: "ㄗㆦㆻ̇ ㄍㄨㄣˊ" }],
  },
  {
    hanji: "性命",
    readings: [{ tl: "sènn-miā", poj: "sèⁿ-miā", tps: "ㄙㆥ˪ ㄇㄧㄚ˫" }],
  },
  {
    hanji: "合作",
    readings: [{ tl: "ha̍p-tsok", poj: "ha̍p-chok", tps: "ㄏㄚㆴ̇ ㄗㆦㆻ" }],
  },
  {
    hanji: "教授",
    readings: [{ tl: "kàu-siū", poj: "kàu-siū", tps: "ㄍㄠ˪ ㄒㄧㄨ˫" }],
  },
  {
    hanji: "倒去",
    readings: [{ tl: "tò--khì", poj: "tò--khì", tps: "ㄉㄛ˪ ˙ㄎㄧ˪" }],
  },
  {
    hanji: "自己",
    readings: [{ tl: "tsū-kí", poj: "chū-kí", tps: "ㄗㄨ˫ ㄍㄧˋ" }],
  },
  {
    hanji: "拄好",
    readings: [{ tl: "tú-hó", poj: "tú-hó", tps: "ㄉㄨˋ ㄏㄛˋ" }],
  },
  {
    hanji: "結束",
    readings: [{ tl: "kiat-sok", poj: "kiat-sok", tps: "ㄍㄧㄚㆵ ㄙㆦㆻ" }],
  },
  {
    hanji: "附近",
    readings: [{ tl: "hù-kīn", poj: "hù-kīn", tps: "ㄏㄨ˪ ㄍㄧㄣ˫" }],
  },
  {
    hanji: "抑是",
    readings: [{ tl: "ia̍h-sī", poj: "ia̍h-sī", tps: "ㄧㄚㆷ̇ ㄒㄧ˫" }],
  },
  {
    hanji: "為何",
    readings: [{ tl: "uī-hô", poj: "ūi-hô", tps: "ㄨㄧ˫ ㄏㄛˊ" }],
  },
  {
    hanji: "智識",
    readings: [{ tl: "tì-sik", poj: "tì-sek", tps: "ㄉㄧ˪ ㄒㄧㆻ" }],
  },
  {
    hanji: "國小",
    readings: [{ tl: "kok-sió", poj: "kok-sió", tps: "ㄍㆦㆻ ㄒㄧㄛˋ" }],
  },
  {
    hanji: "袂使",
    readings: [
      { tl: "bē-sái", poj: "bē-sái", tps: "ㆠㆤ˫ ㄙㄞˋ" },
      { tl: "buē-sái", poj: "bōe-sái", tps: "ㆠㄨㆤ˫ ㄙㄞˋ" },
      { tl: "buě-sái", poj: "bǒe-sái", tps: "ㆠㄨㆤˇ ㄙㄞˋ" },
    ],
  },
  {
    hanji: "力量",
    readings: [{ tl: "li̍k-liōng", poj: "le̍k-liōng", tps: "ㄌㄧㆻ̇ ㄌㄧㆲ˫" }],
  },
  {
    hanji: "翻譯",
    readings: [{ tl: "huan-i̍k", poj: "hoan-e̍k", tps: "ㄏㄨㄢ ㄧㆻ̇" }],
  },
  {
    hanji: "淡薄",
    readings: [{ tl: "tām-po̍h", poj: "tām-po̍h", tps: "ㄉㆰ˫ ㄅㄛㆷ̇" }],
  },
  {
    hanji: "出外",
    readings: [{ tl: "tshut-guā", poj: "chhut-gōa", tps: "ㄘㄨㆵ ㆣㄨㄚ˫" }],
  },
  {
    hanji: "心愛",
    readings: [{ tl: "sim-ài", poj: "sim-ài", tps: "ㄒㄧㆬ ㄞ˪" }],
  },
  {
    hanji: "烏白",
    readings: [{ tl: "oo-pe̍h", poj: "o͘-pe̍h", tps: "ㆦ ㄅㆤㆷ̇" }],
  },
  {
    hanji: "名聲",
    readings: [{ tl: "miâ-siann", poj: "miâ-siaⁿ", tps: "ㄇㄧㄚˊ ㄒㄧㆩ" }],
  },
  {
    hanji: "訓練",
    readings: [{ tl: "hùn-liān", poj: "hùn-liān", tps: "ㄏㄨㄣ˪ ㄌㄧㄢ˫" }],
  },
  {
    hanji: "爸爸",
    readings: [
      { tl: "pa-pa", poj: "pa-pa", tps: "ㄅㄚ ㄅㄚ" },
      { tl: "pá-pah", poj: "pá-pah", tps: "ㄅㄚˋ ㄅㄚㆷ" },
      { tl: "pa-pah", poj: "pa-pah", tps: "ㄅㄚ ㄅㄚㆷ" },
    ],
  },
  {
    hanji: "斟酌",
    readings: [{ tl: "tsim-tsiok", poj: "chim-chiok", tps: "ㄐㄧㆬ ㄐㄧㆦㆻ" }],
  },
  {
    hanji: "悲傷",
    readings: [{ tl: "pi-siong", poj: "pi-siong", tps: "ㄅㄧ ㄒㄧㆲ" }],
  },
  {
    hanji: "外面",
    readings: [{ tl: "guā-bīn", poj: "gōa-bīn", tps: "ㆣㄨㄚ˫ ㆠㄧㄣ˫" }],
  },
  {
    hanji: "和平",
    readings: [{ tl: "hô-pîng", poj: "hô-pêng", tps: "ㄏㄛˊ ㄅㄧㄥˊ" }],
  },
  {
    hanji: "服務",
    readings: [{ tl: "ho̍k-bū", poj: "ho̍k-bū", tps: "ㄏㆦㆻ̇ ㆠㄨ˫" }],
  },
  {
    hanji: "唱歌",
    readings: [{ tl: "tshiùnn-kua", poj: "chhiùⁿ-koa", tps: "ㄑㄧㆫ˪ ㄍㄨㄚ" }],
  },
  {
    hanji: "款待",
    readings: [{ tl: "khuán-thāi", poj: "khoán-thāi", tps: "ㄎㄨㄢˋ ㄊㄞ˫" }],
  },
  {
    hanji: "意識",
    readings: [{ tl: "ì-sik", poj: "ì-sek", tps: "ㄧ˪ ㄒㄧㆻ" }],
  },
  {
    hanji: "城市",
    readings: [{ tl: "siânn-tshī", poj: "siâⁿ-chhī", tps: "ㄒㄧㆩˊ ㄑㄧ˫" }],
  },
  {
    hanji: "歹勢",
    readings: [
      { tl: "pháinn-sè", poj: "pháiⁿ-sè", tps: "ㄆㆮˋ ㄙㆤ˪" },
      { tl: "phái-sè", poj: "phái-sè", tps: "ㄆㄞˋ ㄙㆤ˪" },
    ],
  },
  {
    hanji: "山頂",
    readings: [{ tl: "suann-tíng", poj: "soaⁿ-téng", tps: "ㄙㄨㆩ ㄉㄧㄥˋ" }],
  },
  {
    hanji: "拍算",
    readings: [{ tl: "phah-sǹg", poj: "phah-sǹg", tps: "ㄆㄚㆷ ㄙㆭ˪" }],
  },
  {
    hanji: "一世人",
    readings: [
      { tl: "tsi̍t-sì-lâng", poj: "chi̍t-sì-lâng", tps: "ㄐㄧㆵ̇ ㄒㄧ˪ ㄌㄤˊ" },
    ],
  },
  {
    hanji: "建立",
    readings: [{ tl: "kiàn-li̍p", poj: "kiàn-li̍p", tps: "ㄍㄧㄢ˪ ㄌㄧㆴ̇" }],
  },
  {
    hanji: "夠額",
    readings: [{ tl: "kàu-gia̍h", poj: "kàu-gia̍h", tps: "ㄍㄠ˪ ㆣㄧㄚㆷ̇" }],
  },
  {
    hanji: "單位",
    readings: [{ tl: "tan-uī", poj: "tan-ūi", tps: "ㄉㄢ ㄨㄧ˫" }],
  },
  {
    hanji: "當做",
    readings: [{ tl: "tòng-tsò", poj: "tòng-chò", tps: "ㄉㆲ˪ ㄗㄛ˪" }],
  },
  {
    hanji: "雨水",
    readings: [
      { tl: "hōo-tsuí", poj: "hō͘-chúi", tps: "ㄏㆦ˫ ㄗㄨㄧˋ" },
      { tl: "ú-suí", poj: "ú-súi", tps: "ㄨˋ ㄙㄨㄧˋ" },
    ],
  },
  {
    hanji: "鬧熱",
    readings: [
      { tl: "lāu-jia̍t", poj: "lāu-jia̍t", tps: "ㄌㄠ˫ ㆢㄧㄚㆵ̇" },
      { tl: "lāu-lia̍t", poj: "lāu-lia̍t", tps: "ㄌㄠ˫ ㄌㄧㄚㆵ̇" },
    ],
  },
  {
    hanji: "查某人",
    readings: [
      { tl: "tsa-bóo-lâng", poj: "cha-bó͘-lâng", tps: "ㄗㄚ ㆠㆦˋ ㄌㄤˊ" },
      { tl: "tsa̋-lâng", poj: "chă-lâng", tps: "ㄗㄚˆ ㄌㄤˊ" },
      { tl: "tsa̋u-lâng", poj: "chău-lâng", tps: "ㄗㄠˆ ㄌㄤˊ" },
      { tl: "tsőo-lâng", poj: "chŏ͘-lâng", tps: "ㄗㆦˆ ㄌㄤˊ" },
    ],
  },
  {
    hanji: "新娘",
    readings: [{ tl: "sin-niû", poj: "sin-niû", tps: "ㄒㄧㄣ ㄋㄧㄨˊ" }],
  },
  {
    hanji: "溫暖",
    readings: [{ tl: "un-luán", poj: "un-loán", tps: "ㄨㄣ ㄌㄨㄢˋ" }],
  },
  {
    hanji: "越頭",
    readings: [{ tl: "ua̍t-thâu", poj: "oa̍t-thâu", tps: "ㄨㄚㆵ̇ ㄊㄠˊ" }],
  },
  {
    hanji: "悲哀",
    readings: [{ tl: "pi-ai", poj: "pi-ai", tps: "ㄅㄧ ㄞ" }],
  },
  {
    hanji: "尊重",
    readings: [{ tl: "tsun-tiōng", poj: "chun-tiōng", tps: "ㄗㄨㄣ ㄉㄧㆲ˫" }],
  },
  {
    hanji: "大概",
    readings: [{ tl: "tāi-khài", poj: "tāi-khài", tps: "ㄉㄞ˫ ㄎㄞ˪" }],
  },
  {
    hanji: "心頭",
    readings: [{ tl: "sim-thâu", poj: "sim-thâu", tps: "ㄒㄧㆬ ㄊㄠˊ" }],
  },
  {
    hanji: "陪伴",
    readings: [{ tl: "puê-phuānn", poj: "pôe-phōaⁿ", tps: "ㄅㄨㆤˊ ㄆㄨㆩ˫" }],
  },
  {
    hanji: "淡薄仔",
    readings: [{ tl: "tām-po̍h-á", poj: "tām-po̍h-á", tps: "ㄉㆰ˫ ㄅㄛㆷ̇ ㄚˋ" }],
  },
  {
    hanji: "不滿",
    readings: [{ tl: "put-buán", poj: "put-boán", tps: "ㄅㄨㆵ ㆠㄨㄢˋ" }],
  },
  {
    hanji: "多謝",
    readings: [
      { tl: "to-siā", poj: "to-siā", tps: "ㄉㄛ ㄒㄧㄚ˫" },
      { tl: "to-siǎ", poj: "to-siǎ", tps: "ㄉㄛ ㄒㄧㄚˇ" },
      { tl: "tor-siā", poj: "tor-siā", tps: "ㄉㄜ ㄒㄧㄚ˫" },
    ],
  },
  {
    hanji: "開花",
    readings: [{ tl: "khui-hue", poj: "khui-hoe", tps: "ㄎㄨㄧ ㄏㄨㆤ" }],
  },
  {
    hanji: "產業",
    readings: [{ tl: "sán-gia̍p", poj: "sán-gia̍p", tps: "ㄙㄢˋ ㆣㄧㄚㆴ̇" }],
  },
  {
    hanji: "沓沓仔",
    readings: [
      { tl: "ta̍uh-ta̍uh-á", poj: "ta̍uh-ta̍uh-á", tps: "ㄉㄠㆷ̇ ㄉㄠㆷ̇ ㄚˋ" },
    ],
  },
  {
    hanji: "內容",
    readings: [{ tl: "luē-iông", poj: "lōe-iông", tps: "ㄌㄨㆤ˫ ㄧㆲˊ" }],
  },
  {
    hanji: "雙手",
    readings: [
      { tl: "siang-tshiú", poj: "siang-chhiú", tps: "ㄒㄧㄤ ㄑㄧㄨˋ" },
    ],
  },
  {
    hanji: "慣勢",
    readings: [{ tl: "kuàn-sì", poj: "koàn-sì", tps: "ㄍㄨㄢ˪ ㄒㄧ˪" }],
  },
  {
    hanji: "正式",
    readings: [{ tl: "tsìng-sik", poj: "chèng-sek", tps: "ㄐㄧㄥ˪ ㄒㄧㆻ" }],
  },
  {
    hanji: "寂寞",
    readings: [
      { tl: "tsi̍k-bo̍k", poj: "che̍k-bo̍k", tps: "ㄐㄧㆻ̇ ㆠㆦㆻ̇" },
      { tl: "siok-bo̍k", poj: "siok-bo̍k", tps: "ㄒㄧㆦㆻ ㆠㆦㆻ̇" },
    ],
  },
  {
    hanji: "禮拜日",
    readings: [
      { tl: "lé-pài-ji̍t", poj: "lé-pài-ji̍t", tps: "ㄌㆤˋ ㄅㄞ˪ ㆢㄧㆵ̇" },
    ],
  },
  {
    hanji: "笑容",
    readings: [{ tl: "tshiò-iông", poj: "chhiò-iông", tps: "ㄑㄧㄛ˪ ㄧㆲˊ" }],
  },
  {
    hanji: "深深",
    readings: [{ tl: "tshim-tshim", poj: "chhim-chhim", tps: "ㄑㄧㆬ ㄑㄧㆬ" }],
  },
  {
    hanji: "改善",
    readings: [{ tl: "kái-siān", poj: "kái-siān", tps: "ㄍㄞˋ ㄒㄧㄢ˫" }],
  },
  {
    hanji: "牽手",
    readings: [{ tl: "khan-tshiú", poj: "khan-chhiú", tps: "ㄎㄢ ㄑㄧㄨˋ" }],
  },
  {
    hanji: "訪問",
    readings: [{ tl: "hóng-būn", poj: "hóng-būn", tps: "ㄏㆲˋ ㆠㄨㄣ˫" }],
  },
  {
    hanji: "憂悶",
    readings: [{ tl: "iu-būn", poj: "iu-būn", tps: "ㄧㄨ ㆠㄨㄣ˫" }],
  },
  {
    hanji: "少年人",
    readings: [
      {
        tl: "siàu-liân-lâng",
        poj: "siàu-liân-lâng",
        tps: "ㄒㄧㄠ˪ ㄌㄧㄢˊ ㄌㄤˊ",
      },
    ],
  },
  {
    hanji: "了了",
    readings: [{ tl: "liáu-liáu", poj: "liáu-liáu", tps: "ㄌㄧㄠˋ ㄌㄧㄠˋ" }],
  },
  {
    hanji: "出版",
    readings: [{ tl: "tshut-pán", poj: "chhut-pán", tps: "ㄘㄨㆵ ㄅㄢˋ" }],
  },
  {
    hanji: "經營",
    readings: [{ tl: "king-îng", poj: "keng-êng", tps: "ㄍㄧㄥ ㄧㄥˊ" }],
  },
  {
    hanji: "流浪",
    readings: [{ tl: "liû-lōng", poj: "liû-lōng", tps: "ㄌㄧㄨˊ ㄌㆲ˫" }],
  },
  {
    hanji: "查埔人",
    readings: [
      { tl: "tsa-poo-lâng", poj: "cha-po͘-lâng", tps: "ㄗㄚ ㄅㆦ ㄌㄤˊ" },
      { tl: "ta-poo-lâng", poj: "ta-po͘-lâng", tps: "ㄉㄚ ㄅㆦ ㄌㄤˊ" },
    ],
  },
  {
    hanji: "隔壁",
    readings: [{ tl: "keh-piah", poj: "keh-piah", tps: "ㄍㆤㆷ ㄅㄧㄚㆷ" }],
  },
  {
    hanji: "群眾",
    readings: [{ tl: "kûn-tsiòng", poj: "kûn-chiòng", tps: "ㄍㄨㄣˊ ㄐㄧㆲ˪" }],
  },
  {
    hanji: "到位",
    readings: [{ tl: "kàu-uī", poj: "kàu-ūi", tps: "ㄍㄠ˪ ㄨㄧ˫" }],
  },
  {
    hanji: "冤家",
    readings: [{ tl: "uan-ke", poj: "oan-ke", tps: "ㄨㄢ ㄍㆤ" }],
  },
  {
    hanji: "駛車",
    readings: [{ tl: "sái-tshia", poj: "sái-chhia", tps: "ㄙㄞˋ ㄑㄧㄚ" }],
  },
  {
    hanji: "議論",
    readings: [{ tl: "gī-lūn", poj: "gī-lūn", tps: "ㆣㄧ˫ ㄌㄨㄣ˫" }],
  },
  {
    hanji: "序大",
    readings: [{ tl: "sī-tuā", poj: "sī-tōa", tps: "ㄒㄧ˫ ㄉㄨㄚ˫" }],
  },
  {
    hanji: "觀光",
    readings: [{ tl: "kuan-kong", poj: "koan-kong", tps: "ㄍㄨㄢ ㄍㆲ" }],
  },
  {
    hanji: "燒酒",
    readings: [{ tl: "sio-tsiú", poj: "sio-chiú", tps: "ㄒㄧㄛ ㄐㄧㄨˋ" }],
  },
  {
    hanji: "鬥相共",
    readings: [
      { tl: "tàu-sann-kāng", poj: "tàu-saⁿ-kāng", tps: "ㄉㄠ˪ ㄙㆩ ㄍㄤ˫" },
      { tl: "tàu-sann-kǎng", poj: "tàu-saⁿ-kǎng", tps: "ㄉㄠ˪ ㄙㆩ ㄍㄤˇ" },
    ],
  },
  {
    hanji: "配合",
    readings: [{ tl: "phuè-ha̍p", poj: "phòe-ha̍p", tps: "ㄆㄨㆤ˪ ㄏㄚㆴ̇" }],
  },
  {
    hanji: "同意",
    readings: [{ tl: "tông-ì", poj: "tông-ì", tps: "ㄉㆲˊ ㄧ˪" }],
  },
  {
    hanji: "共同",
    readings: [{ tl: "kiōng-tông", poj: "kiōng-tông", tps: "ㄍㄧㆲ˫ ㄉㆲˊ" }],
  },
  {
    hanji: "約束",
    readings: [{ tl: "iok-sok", poj: "iok-sok", tps: "ㄧㆦㆻ ㄙㆦㆻ" }],
  },
  {
    hanji: "出發",
    readings: [{ tl: "tshut-huat", poj: "chhut-hoat", tps: "ㄘㄨㆵ ㄏㄨㄚㆵ" }],
  },
  {
    hanji: "當地",
    readings: [{ tl: "tong-tē", poj: "tong-tē", tps: "ㄉㆲ ㄉㆤ˫" }],
  },
  {
    hanji: "忍耐",
    readings: [
      { tl: "jím-nāi", poj: "jím-nāi", tps: "ㆢㄧㆬˋ ㄋㄞ˫" },
      { tl: "lím-nāi", poj: "lím-nāi", tps: "ㄌㄧㆬˋ ㄋㄞ˫" },
    ],
  },
  {
    hanji: "想講",
    readings: [{ tl: "siūnn-kóng", poj: "siūⁿ-kóng", tps: "ㄒㄧㆫ˫ ㄍㆲˋ" }],
  },
  {
    hanji: "強欲",
    readings: [{ tl: "kiōng-beh", poj: "kiōng-beh", tps: "ㄍㄧㆲ˫ ㆠㆤㆷ" }],
  },
  {
    hanji: "存在",
    readings: [{ tl: "tsûn-tsāi", poj: "chûn-chāi", tps: "ㄗㄨㄣˊ ㄗㄞ˫" }],
  },
  {
    hanji: "頂懸",
    readings: [{ tl: "tíng-kuân", poj: "téng-koân", tps: "ㄉㄧㄥˋ ㄍㄨㄢˊ" }],
  },
  {
    hanji: "基礎",
    readings: [{ tl: "ki-tshóo", poj: "ki-chhó͘", tps: "ㄍㄧ ㄘㆦˋ" }],
  },
  {
    hanji: "空間",
    readings: [
      { tl: "khong-kan", poj: "khong-kan", tps: "ㄎㆲ ㄍㄢ" },
      { tl: "khang-king", poj: "khang-keng", tps: "ㄎㄤ ㄍㄧㄥ" },
    ],
  },
  {
    hanji: "細漢",
    readings: [{ tl: "suè-hàn", poj: "sòe-hàn", tps: "ㄙㄨㆤ˪ ㄏㄢ˪" }],
  },
  {
    hanji: "緊張",
    readings: [{ tl: "kín-tiunn", poj: "kín-tiuⁿ", tps: "ㄍㄧㄣˋ ㄉㄧㆫ" }],
  },
  {
    hanji: "雙人",
    readings: [{ tl: "siang-lâng", poj: "siang-lâng", tps: "ㄒㄧㄤ ㄌㄤˊ" }],
  },
  {
    hanji: "體驗",
    readings: [{ tl: "thé-giām", poj: "thé-giām", tps: "ㄊㆤˋ ㆣㄧㆰ˫" }],
  },
  {
    hanji: "集團",
    readings: [{ tl: "tsi̍p-thuân", poj: "chi̍p-thoân", tps: "ㄐㄧㆴ̇ ㄊㄨㄢˊ" }],
  },
  {
    hanji: "糞埽",
    readings: [
      { tl: "pùn-sò", poj: "pùn-sò", tps: "ㄅㄨㄣ˪ ㄙㄛ˪" },
      { tl: "pùn-sòr", poj: "pùn-sòr", tps: "ㄅㄨㄣ˪ ㄙㄜ˪" },
    ],
  },
  {
    hanji: "大部份",
    readings: [
      { tl: "tuā-pōo-hūn", poj: "tōa-pō͘-hūn", tps: "ㄉㄨㄚ˫ ㄅㆦ˫ ㄏㄨㄣ˫" },
    ],
  },
  {
    hanji: "盡忠",
    readings: [{ tl: "tsīn-tiong", poj: "chīn-tiong", tps: "ㄐㄧㄣ˫ ㄉㄧㆲ" }],
  },
  {
    hanji: "方向",
    readings: [{ tl: "hong-hiòng", poj: "hong-hiòng", tps: "ㄏㆲ ㄏㄧㆲ˪" }],
  },
  {
    hanji: "基本",
    readings: [{ tl: "ki-pún", poj: "ki-pún", tps: "ㄍㄧ ㄅㄨㄣˋ" }],
  },
  {
    hanji: "現象",
    readings: [{ tl: "hiān-siōng", poj: "hiān-siōng", tps: "ㄏㄧㄢ˫ ㄒㄧㆲ˫" }],
  },
  {
    hanji: "部長",
    readings: [{ tl: "pōo-tiúnn", poj: "pō͘-tiúⁿ", tps: "ㄅㆦ˫ ㄉㄧㆫˋ" }],
  },
  {
    hanji: "白賊",
    readings: [
      { tl: "pe̍h-tsha̍t", poj: "pe̍h-chha̍t", tps: "ㄅㆤㆷ̇ ㄘㄚㆵ̇" },
      { tl: "pē-tsha̍t", poj: "pē-chha̍t", tps: "ㄅㆤ˫ ㄘㄚㆵ̇" },
    ],
  },
  {
    hanji: "風俗",
    readings: [{ tl: "hong-sio̍k", poj: "hong-sio̍k", tps: "ㄏㆲ ㄒㄧㆦㆻ̇" }],
  },
  {
    hanji: "維持",
    readings: [{ tl: "î-tshî", poj: "î-chhî", tps: "ㄧˊ ㄑㄧˊ" }],
  },
  {
    hanji: "公車",
    readings: [{ tl: "kong-tshia", poj: "kong-chhia", tps: "ㄍㆲ ㄑㄧㄚ" }],
  },
  {
    hanji: "身軀邊",
    readings: [
      { tl: "sin-khu-pinn", poj: "sin-khu-piⁿ", tps: "ㄒㄧㄣ ㄎㄨ ㄅㆪ" },
    ],
  },
  {
    hanji: "建築",
    readings: [{ tl: "kiàn-tio̍k", poj: "kiàn-tio̍k", tps: "ㄍㄧㄢ˪ ㄉㄧㆦㆻ̇" }],
  },
  {
    hanji: "天星",
    readings: [{ tl: "thinn-tshinn", poj: "thiⁿ-chhiⁿ", tps: "ㄊㆪ ㄑㆪ" }],
  },
  {
    hanji: "媽媽",
    readings: [
      { tl: "má-mah", poj: "má-mah", tps: "ㄇㄚˋ ㄇㄚㆷ" },
      { tl: "ma-ma", poj: "ma-ma", tps: "ㄇㄚ ㄇㄚ" },
      { tl: "ma-mah", poj: "ma-mah", tps: "ㄇㄚ ㄇㄚㆷ" },
    ],
  },
  {
    hanji: "遊行",
    readings: [{ tl: "iû-hîng", poj: "iû-hêng", tps: "ㄧㄨˊ ㄏㄧㄥˊ" }],
  },
  {
    hanji: "倒轉來",
    readings: [
      { tl: "tò-tńg--lâi", poj: "tò-tńg--lâi", tps: "ㄉㄛ˪ ㄉㆭˋ ˙ㄌㄞˊ" },
    ],
  },
  {
    hanji: "同情",
    readings: [{ tl: "tông-tsîng", poj: "tông-chêng", tps: "ㄉㆲˊ ㄐㄧㄥˊ" }],
  },
  {
    hanji: "農業",
    readings: [{ tl: "lông-gia̍p", poj: "lông-gia̍p", tps: "ㄌㆲˊ ㆣㄧㄚㆴ̇" }],
  },
  {
    hanji: "喘氣",
    readings: [
      { tl: "tshuán-khuì", poj: "chhoán-khùi", tps: "ㄘㄨㄢˋ ㄎㄨㄧ˪" },
    ],
  },
  {
    hanji: "會失禮",
    readings: [
      { tl: "huē-sit-lé", poj: "hōe-sit-lé", tps: "ㄏㄨㆤ˫ ㄒㄧㆵ ㄌㆤˋ" },
      { tl: "hē-sit-lé", poj: "hē-sit-lé", tps: "ㄏㆤ˫ ㄒㄧㆵ ㄌㆤˋ" },
    ],
  },
  {
    hanji: "跤踏車",
    readings: [
      { tl: "kha-ta̍h-tshia", poj: "kha-ta̍h-chhia", tps: "ㄎㄚ ㄉㄚㆷ̇ ㄑㄧㄚ" },
    ],
  },
  {
    hanji: "路線",
    readings: [{ tl: "lōo-suànn", poj: "lō͘-sòaⁿ", tps: "ㄌㆦ˫ ㄙㄨㆩ˪" }],
  },
  {
    hanji: "公共",
    readings: [{ tl: "kong-kiōng", poj: "kong-kiōng", tps: "ㄍㆲ ㄍㄧㆲ˫" }],
  },
  {
    hanji: "好好仔",
    readings: [{ tl: "hó-hó-á", poj: "hó-hó-á", tps: "ㄏㄛˋ ㄏㄛˋ ㄚˋ" }],
  },
  {
    hanji: "翁仔某",
    readings: [{ tl: "ang-á-bóo", poj: "ang-á-bó͘", tps: "ㄤ ㄚˋ ㆠㆦˋ" }],
  },
  {
    hanji: "通好",
    readings: [{ tl: "thang-hó", poj: "thang-hó", tps: "ㄊㄤ ㄏㄛˋ" }],
  },
  {
    hanji: "王子",
    readings: [{ tl: "ông-tsú", poj: "ông-chú", tps: "ㆲˊ ㄗㄨˋ" }],
  },
  {
    hanji: "一點仔",
    readings: [
      { tl: "tsi̍t-tiám-á", poj: "chi̍t-tiám-á", tps: "ㄐㄧㆵ̇ ㄉㄧㆰˋ ㄚˋ" },
    ],
  },
  {
    hanji: "布袋戲",
    readings: [{ tl: "pòo-tē-hì", poj: "pò͘-tē-hì", tps: "ㄅㆦ˪ ㄉㆤ˫ ㄏㄧ˪" }],
  },
  {
    hanji: "階段",
    readings: [{ tl: "kai-tuānn", poj: "kai-tōaⁿ", tps: "ㄍㄞ ㄉㄨㆩ˫" }],
  },
  {
    hanji: "同時",
    readings: [{ tl: "tông-sî", poj: "tông-sî", tps: "ㄉㆲˊ ㄒㄧˊ" }],
  },
  {
    hanji: "先生",
    readings: [
      { tl: "sian-senn", poj: "sian-seⁿ", tps: "ㄒㄧㄢ ㄙㆥ" },
      { tl: "sian-sinn", poj: "sian-siⁿ", tps: "ㄒㄧㄢ ㄒㆪ" },
      { tl: "sin-senn", poj: "sin-seⁿ", tps: "ㄒㄧㄣ ㄙㆥ" },
    ],
  },
  {
    hanji: "咒誓",
    readings: [
      { tl: "tsiù-tsuā", poj: "chiù-chōa", tps: "ㄐㄧㄨ˪ ㄗㄨㄚ˫" },
      { tl: "tsiù-tsuǎ", poj: "chiù-chǒa", tps: "ㄐㄧㄨ˪ ㄗㄨㄚˇ" },
    ],
  },
  {
    hanji: "管制",
    readings: [{ tl: "kuán-tsè", poj: "koán-chè", tps: "ㄍㄨㄢˋ ㄗㆤ˪" }],
  },
  {
    hanji: "袂記得",
    readings: [
      { tl: "bē-kì-tit", poj: "bē-kì-tit", tps: "ㆠㆤ˫ ㄍㄧ˪ ㄉㄧㆵ" },
      { tl: "buē-kì-tit", poj: "bōe-kì-tit", tps: "ㆠㄨㆤ˫ ㄍㄧ˪ ㄉㄧㆵ" },
    ],
  },
  {
    hanji: "不止仔",
    readings: [{ tl: "put-tsí-á", poj: "put-chí-á", tps: "ㄅㄨㆵ ㄐㄧˋ ㄚˋ" }],
  },
  {
    hanji: "享受",
    readings: [{ tl: "hiáng-siū", poj: "hiáng-siū", tps: "ㄏㄧㄤˋ ㄒㄧㄨ˫" }],
  },
  {
    hanji: "廣告",
    readings: [{ tl: "kóng-kò", poj: "kóng-kò", tps: "ㄍㆲˋ ㄍㄛ˪" }],
  },
  {
    hanji: "自我",
    readings: [{ tl: "tsū-ngóo", poj: "chū-ngó͘", tps: "ㄗㄨ˫ ㄫㆦˋ" }],
  },
  {
    hanji: "驕傲",
    readings: [{ tl: "kiau-ngōo", poj: "kiau-ngō͘", tps: "ㄍㄧㄠ ㄫㆦ˫" }],
  },
  {
    hanji: "偶像",
    readings: [{ tl: "ngóo-siōng", poj: "ngó͘-siōng", tps: "ㄫㆦˋ ㄒㄧㆲ˫" }],
  },
  {
    hanji: "規身軀",
    readings: [
      { tl: "kui-sin-khu", poj: "kui-sin-khu", tps: "ㄍㄨㄧ ㄒㄧㄣ ㄎㄨ" },
    ],
  },
  {
    hanji: "無影",
    readings: [{ tl: "bô-iánn", poj: "bô-iáⁿ", tps: "ㆠㄛˊ ㄧㆩˋ" }],
  },
  {
    hanji: "慢慢仔",
    readings: [{ tl: "bān-bān-á", poj: "bān-bān-á", tps: "ㆠㄢ˫ ㆠㄢ˫ ㄚˋ" }],
  },
  {
    hanji: "手機仔",
    readings: [
      { tl: "tshiú-ki-á", poj: "chhiú-ki-á", tps: "ㄑㄧㄨˋ ㄍㄧ ㄚˋ" },
    ],
  },
  {
    hanji: "歹人",
    readings: [{ tl: "pháinn-lâng", poj: "pháiⁿ-lâng", tps: "ㄆㆮˋ ㄌㄤˊ" }],
  },
  {
    hanji: "做生理",
    readings: [
      { tl: "tsò-sing-lí", poj: "chò-seng-lí", tps: "ㄗㄛ˪ ㄒㄧㄥ ㄌㄧˋ" },
    ],
  },
  {
    hanji: "無細膩",
    readings: [
      { tl: "bô-sè-jī", poj: "bô-sè-jī", tps: "ㆠㄛˊ ㄙㆤ˪ ㆢㄧ˫" },
      { tl: "bô-suè-lī", poj: "bô-sòe-lī", tps: "ㆠㄛˊ ㄙㄨㆤ˪ ㄌㄧ˫" },
    ],
  },
  {
    hanji: "飛行機",
    readings: [
      { tl: "hue-lîng-ki", poj: "hoe-lêng-ki", tps: "ㄏㄨㆤ ㄌㄧㄥˊ ㄍㄧ" },
      { tl: "hui-hîng-ki", poj: "hui-hêng-ki", tps: "ㄏㄨㄧ ㄏㄧㄥˊ ㄍㄧ" },
      { tl: "pue-lîng-ki", poj: "poe-lêng-ki", tps: "ㄅㄨㆤ ㄌㄧㄥˊ ㄍㄧ" },
      { tl: "hui-lîng-ki", poj: "hui-lêng-ki", tps: "ㄏㄨㄧ ㄌㄧㄥˊ ㄍㄧ" },
      { tl: "hue-nn̄g-ki", poj: "hoe-nn̄g-ki", tps: "ㄏㄨㆤ ㄋㆭ˫ ㄍㄧ" },
    ],
  },
  {
    hanji: "圖書館",
    readings: [
      { tl: "tôo-su-kuán", poj: "tô͘-su-koán", tps: "ㄉㆦˊ ㄙㄨ ㄍㄨㄢˋ" },
    ],
  },
  {
    hanji: "檨仔",
    readings: [
      { tl: "suāinn--á", poj: "soāiⁿ--á", tps: "ㄙㄨㆮ˫ ˙ㄚˋ" },
      { tl: "suān--á", poj: "soān--á", tps: "ㄙㄨㄢ˫ ˙ㄚˋ" },
      { tl: "suǎinn-á", poj: "soǎiⁿ-á", tps: "ㄙㄨㆮˇ ㄚˋ" },
      { tl: "suāinn-á", poj: "soāiⁿ-á", tps: "ㄙㄨㆮ˫ ㄚˋ" },
    ],
  },
  {
    hanji: "橫直",
    readings: [
      { tl: "huâinn-ti̍t", poj: "hoâiⁿ-ti̍t", tps: "ㄏㄨㆮˊ ㄉㄧㆵ̇" },
      { tl: "huînn-ti̍t", poj: "hûiⁿ-ti̍t", tps: "ㄏㄨㆪˊ ㄉㄧㆵ̇" },
    ],
  },
  {
    hanji: "有時仔",
    readings: [{ tl: "ū-sî-á", poj: "ū-sî-á", tps: "ㄨ˫ ㄒㄧˊ ㄚˋ" }],
  },
  {
    hanji: "囡仔人",
    readings: [
      { tl: "gín-á-lâng", poj: "gín-á-lâng", tps: "ㆣㄧㄣˋ ㄚˋ ㄌㄤˊ" },
    ],
  },
  {
    hanji: "寒天",
    readings: [{ tl: "kuânn-thinn", poj: "kôaⁿ-thiⁿ", tps: "ㄍㄨㆩˊ ㄊㆪ" }],
  },
  {
    hanji: "月娘",
    readings: [{ tl: "ge̍h-niû", poj: "ge̍h-niû", tps: "ㆣㆤㆷ̇ ㄋㄧㄨˊ" }],
  },
  {
    hanji: "窗仔門",
    readings: [
      { tl: "thang-á-mn̂g", poj: "thang-á-mn̂g", tps: "ㄊㄤ ㄚˋ ㄇㆭˊ" },
    ],
  },
  {
    hanji: "菜市仔",
    readings: [
      { tl: "tshài-tshī-á", poj: "chhài-chhī-á", tps: "ㄘㄞ˪ ㄑㄧ˫ ㄚˋ" },
    ],
  },
  {
    hanji: "衫仔褲",
    readings: [{ tl: "sann-á-khòo", poj: "saⁿ-á-khò͘", tps: "ㄙㆩ ㄚˋ ㄎㆦ˪" }],
  },
  {
    hanji: "郵局",
    readings: [{ tl: "iû-kio̍k", poj: "iû-kio̍k", tps: "ㄧㄨˊ ㄍㄧㆦㆻ̇" }],
  },
  {
    hanji: "咧欲",
    readings: [{ tl: "teh-beh", poj: "teh-beh", tps: "ㄉㆤㆷ ㆠㆤㆷ" }],
  },
  {
    hanji: "泅水",
    readings: [{ tl: "siû-tsuí", poj: "siû-chúi", tps: "ㄒㄧㄨˊ ㄗㄨㄧˋ" }],
  },
  {
    hanji: "三不五時",
    readings: [
      {
        tl: "sam-put-gōo-sî",
        poj: "sam-put-gō͘-sî",
        tps: "ㄙㆰ ㄅㄨㆵ ㆣㆦ˫ ㄒㄧˊ",
      },
    ],
  },
  {
    hanji: "好玄",
    readings: [{ tl: "hònn-hiân", poj: "hòⁿ-hiân", tps: "ㄏㆧ˪ ㄏㄧㄢˊ" }],
  },
  {
    hanji: "會用得",
    readings: [
      { tl: "ē-īng-tit", poj: "ē-ēng-tit", tps: "ㆤ˫ ㄧㄥ˫ ㄉㄧㆵ" },
      { tl: "ē-īng--eh", poj: "ē-ēng--eh", tps: "ㆤ˫ ㄧㄥ˫ ˙ㆤㆷ" },
    ],
  },
  {
    hanji: "好奇",
    readings: [{ tl: "hònn-kî", poj: "hòⁿ-kî", tps: "ㄏㆧ˪ ㄍㄧˊ" }],
  },
  {
    hanji: "歹看",
    readings: [
      { tl: "pháinn-khuànn", poj: "pháiⁿ-khòaⁿ", tps: "ㄆㆮˋ ㄎㄨㆩ˪" },
    ],
  },
  {
    hanji: "讀冊人",
    readings: [
      {
        tl: "tha̍k-tsheh-lâng",
        poj: "tha̍k-chheh-lâng",
        tps: "ㄊㄚㆻ̇ ㄘㆤㆷ ㄌㄤˊ",
      },
    ],
  },
  {
    hanji: "指頭仔",
    readings: [
      { tl: "tsíng-thâu-á", poj: "chéng-thâu-á", tps: "ㄐㄧㄥˋ ㄊㄠˊ ㄚˋ" },
      { tl: "tsńg-thâu--á", poj: "chńg-thâu--á", tps: "ㄗㆭˋ ㄊㄠˊ ˙ㄚˋ" },
      { tl: "tsín-thâu--á", poj: "chín-thâu--á", tps: "ㄐㄧㄣˋ ㄊㄠˊ ˙ㄚˋ" },
    ],
  },
  {
    hanji: "否認",
    readings: [
      { tl: "hónn-jīn", poj: "hóⁿ-jīn", tps: "ㄏㆧˋ ㆢㄧㄣ˫" },
      { tl: "hónn-līn", poj: "hóⁿ-līn", tps: "ㄏㆧˋ ㄌㄧㄣ˫" },
    ],
  },
  {
    hanji: "肩胛頭",
    readings: [
      { tl: "king-kah-thâu", poj: "keng-kah-thâu", tps: "ㄍㄧㄥ ㄍㄚㆷ ㄊㄠˊ" },
    ],
  },
  {
    hanji: "關門",
    readings: [{ tl: "kuainn-mn̂g", poj: "koaiⁿ-mn̂g", tps: "ㄍㄨㆮ ㄇㆭˊ" }],
  },
  {
    hanji: "高麗菜",
    readings: [
      { tl: "ko-lê-tshài", poj: "ko-lê-chhài", tps: "ㄍㄛ ㄌㆤˊ ㄘㄞ˪" },
    ],
  },
  {
    hanji: "落雨天",
    readings: [
      { tl: "lo̍h-hōo-thinn", poj: "lo̍h-hō͘-thiⁿ", tps: "ㄌㄛㆷ̇ ㄏㆦ˫ ㄊㆪ" },
    ],
  },
  {
    hanji: "紅毛塗",
    readings: [
      { tl: "âng-mn̂g-thôo", poj: "âng-mn̂g-thô͘", tps: "ㄤˊ ㄇㆭˊ ㄊㆦˊ" },
      { tl: "âng-môo-thôo", poj: "âng-mô͘-thô͘", tps: "ㄤˊ ㄇㆦˊ ㄊㆦˊ" },
      { tl: "â-bûn-thôo", poj: "â-bûn-thô͘", tps: "ㄚˊ ㆠㄨㄣˊ ㄊㆦˊ" },
      { tl: "âng-bûn-thôo", poj: "âng-bûn-thô͘", tps: "ㄤˊ ㆠㄨㄣˊ ㄊㆦˊ" },
    ],
  },
  {
    hanji: "予我",
    readings: [{ tl: "hōo--guá", poj: "hō͘--góa", tps: "ㄏㆦ˫ ˙ㆣㄨㄚˋ" }],
  },
  {
    hanji: "計程車",
    readings: [
      {
        tl: "kè-thîng-tshia",
        poj: "kè-thêng-chhia",
        tps: "ㄍㆤ˪ ㄊㄧㄥˊ ㄑㄧㄚ",
      },
    ],
  },
  {
    hanji: "煞心",
    readings: [{ tl: "sannh-sim", poj: "saⁿh-sim", tps: "ㄙㆩㆷ ㄒㄧㆬ" }],
  },
  {
    hanji: "懂嚇",
    readings: [{ tl: "táng-hiannh", poj: "táng-hiaⁿh", tps: "ㄉㄤˋ ㄏㄧㆩㆷ" }],
  },
  {
    hanji: "搭嚇",
    readings: [{ tl: "tah-hiannh", poj: "tah-hiaⁿh", tps: "ㄉㄚㆷ ㄏㄧㆩㆷ" }],
  },
  {
    hanji: "無去",
    readings: [
      { tl: "bô--khì", poj: "bô--khì", tps: "ㆠㄛˊ ˙ㄎㄧ˪" },
      { tl: "bô khì", poj: "bô khì", tps: "ㆠㄛˊ ㄎㄧ˪" },
    ],
  },
  {
    hanji: "展開",
    readings: [{ tl: "thián-khui", poj: "thián-khui", tps: "ㄊㄧㄢˋ ㄎㄨㄧ" }],
  },
];
