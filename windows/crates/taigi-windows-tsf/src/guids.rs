//! Every GUID this text service owns. Allocated 2026-08-29 (roadmap Phase
//! 0). Never reuse another IME's.

use windows::core::GUID;

/// The COM class the host creates (`CLSID\{…}\InProcServer32`).
pub const CLSID_TEXT_SERVICE: GUID = GUID::from_u128(0x32C28A51_8939_4C8F_8F29_037F9FD3CF0A);
/// The one language profile, under LANGID 0x0404.
pub const GUID_PROFILE: GUID = GUID::from_u128(0xDCC522F5_B3FC_4D81_98DD_E4E0FD965DC8);
/// The display attribute the composition's preedit is drawn with (PR5b).
pub const GUID_DISPLAY_ATTRIBUTE_INPUT: GUID =
    GUID::from_u128(0xEE6EAB46_FF70_47D6_AEEA_F1E1C3C40234);
/// The UI-less candidate list element (`ITfUIElement::GetGUID`).
pub const GUID_CANDIDATE_UI_ELEMENT: GUID = GUID::from_u128(0xA4C87E11_DF98_4062_BC51_327C4C2043E9);
/// Preserved key: open the settings window (PR5b registers it).
pub const GUID_PRESERVED_KEY_SETTINGS: GUID =
    GUID::from_u128(0x1CED3F86_EFD5_4332_B166_68A1763E98CA);
/// Preserved key: TL ↔ POJ (PR5b registers it).
pub const GUID_PRESERVED_KEY_ROMANIZATION: GUID =
    GUID::from_u128(0x566EAAED_32AC_422E_9ACE_2A2A30EBC413);
/// Preserved key: TPS ↔ the romanization last used (allocated 2026-10-03,
/// desktop TPS P3).
pub const GUID_PRESERVED_KEY_TPS: GUID = GUID::from_u128(0xB07A3818_1679_4AC0_8E4F_A8591785683B);
/// Preserved key: show / hide the TPS key panel (allocated 2026-10-04,
/// desktop TPS P5).
pub const GUID_PRESERVED_KEY_TPS_KEYBOARD: GUID =
    GUID::from_u128(0x82370B94_C189_4F95_A926_D4B15EF27E18);
/// Preserved key: cycle Candidate Display (allocated 2026-09-02 for the shortcut).
pub const GUID_PRESERVED_KEY_CYCLE_CANDIDATE_DISPLAY_MODE: GUID =
    GUID::from_u128(0xD9F5E060_8D5F_4A05_86AF_CF6B2F5F9EB6);
/// Preserved key: toggle the symbol picker (allocated 2026-09-11: the key sink
/// never saw the chord, `ShortcutAction::needs_key_context`).
pub const GUID_PRESERVED_KEY_SYMBOL_PICKER: GUID =
    GUID::from_u128(0x2314D70DC04C4C839D2AC36A193743D6);
/// Preserved key: toggle the Telex guide (allocated 2026-09-09 for the shortcut).
pub const GUID_PRESERVED_KEY_TELEX_GUIDE: GUID =
    GUID::from_u128(0xE78B520C_3DCD_43FE_B3D7_492D2185E03F);

/// Traditional Chinese (Taiwan). The ONLY profile language (roadmap W7,
/// Codex F5): no duplicate under en-US.
pub const LANGID_ZH_TW: u16 = 0x0404;
