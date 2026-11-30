// Unit tests for CustomLayoutLink (the share link of a custom layout) and CustomLayoutTables.imported:
// round trip, records written by iOS, and what an untrusted link may not carry. Mirrors iOS
// CustomLayoutLinkTests.

package com.siansiansu.taigikeyboard.ime.text.layout

import com.siansiansu.taigikeyboard.ime.text.layout.LayoutTestAssets.tables
import com.siansiansu.taigikeyboard.ime.text.layout.LayoutTestAssets.unchanged
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.Base64

class CustomLayoutLinkTest {
    private companion object {
        /**
         * Records iOS writes (`CustomLayoutLink.url(for:)` payloads), one per base and script: the first
         * two keys swapped, the third removed (null), the emoji key removed, a long-press list on the
         * first key. Captured from iOS `CustomLayout(name:base:script:)` on 2026-12-01.
         */
        val iosRecords =
            listOf(
                """{"base":"phahTaigi","callouts":{"?":["1","2"]},"functionKeys":["shift","backspace","numeric","emoji","space","translate","return"],"hasEmojiKey":false,"isUniversal":true,"keys":["?","!",null,"r","t","y","u","i","o","p","a","s","d","f","g","h","j","k","l","-",",",".","c","v","b","n","m"],"name":"iOS phahTaigi TL","script":"tl"}""",
                """{"base":"phahTaigi","callouts":{"?":["1","2"]},"functionKeys":["shift","backspace","numeric","emoji","space","translate","return"],"hasEmojiKey":false,"isUniversal":true,"keys":["?","!",null,"r","t","y","u","i","o","p","a","s","d","f","g","h","j","k","l","-",",",".","c","v","b","n","m"],"name":"iOS phahTaigi POJ","script":"poj"}""",
                """{"base":"qwerty","callouts":{"w":["1","2"]},"functionKeys":["shift","backspace","numeric","emoji","space","translate","return"],"hasEmojiKey":false,"isUniversal":false,"keys":["w","q",null,"r","t","y","u","i","o","p","a","s","d","f","g","h","j","k","l","z","x","c","v","b","n","m",",","-"],"name":"iOS qwerty TL","script":"tl"}""",
                """{"base":"qwerty","callouts":{"w":["1","2"]},"functionKeys":["shift","backspace","numeric","emoji","space","translate","return"],"hasEmojiKey":false,"isUniversal":false,"keys":["w","q",null,"r","t","y","u","i","o","p","a","s","d","f","g","h","j","k","l","o͘","z","x","c","v","b","n","m",",","-"],"name":"iOS qwerty POJ","script":"poj"}""",
                """{"base":"moe1","callouts":{"?":["1","2"]},"functionKeys":["shift","backspace","numeric","emoji","space","translate","return"],"hasEmojiKey":false,"isUniversal":false,"keys":["?","*",null,"r","t","y","u","i","o","p","a","s","d","f","g","h","j","k","l","-",",",".","(",")","b","n","m"],"name":"iOS moe1 TL","script":"tl"}""",
                """{"base":"moe1","callouts":{"?":["1","2"]},"functionKeys":["shift","backspace","numeric","emoji","space","translate","return"],"hasEmojiKey":false,"isUniversal":false,"keys":["?","*",null,"r","t","y","u","i","o","p","a","s","d","f","g","h","j","k","l","-",",",".","c","v","b","n","m"],"name":"iOS moe1 POJ","script":"poj"}""",
                """{"base":"moe2","callouts":{"ph":["1","2"]},"functionKeys":["shift","backspace","numeric","emoji","space","translate","return"],"hasEmojiKey":false,"isUniversal":false,"keys":["ph","p",null,"b","ts","tsh","a","i","o","oo","t","th","n","l","s","j","u","e","r","-","k","kh","ng","g","h","nn","?",",","."],"name":"iOS moe2 TL","script":"tl"}""",
                """{"base":"moe2","callouts":{"ph":["1","2"]},"functionKeys":["shift","backspace","numeric","emoji","space","translate","return"],"hasEmojiKey":false,"isUniversal":false,"keys":["ph","p",null,"b","ch","chh","a","i","o","o͘","t","th","n","l","s","j","u","e","r","-","k","kh","ng","g","h","nn","?",",","."],"name":"iOS moe2 POJ","script":"poj"}""",
                """{"base":"tps","callouts":{"ˋ":["1","2"]},"functionKeys":["backspace","numeric","space","emoji","return"],"hasEmojiKey":false,"isUniversal":false,"keys":["ˋ","ㆠ",null,"ㆣ","ˊ","ˇ","˫","˙","ㆪ","ㆩ","ㄅ","ㄉ","ㄍ","ㄏ","ㄧ","ㄚ","ㄞ","ㄤ","ㆫ","ㆧ","ㄆ","ㄊ","ㄎ","ㄗ","ㄨ","ㄛ","ㄠ","ㆲ","ㆥ","ㆮ","ㄇ","ㄋ","ㄫ","ㄘ","ㄜ","ㆦ","ㄢ","ㆰ",",","ㄌ","ㆡ","ㄙ","ㆨ","ㆤ"],"name":"iOS tps TL","script":"tl"}""",
            )

        /** A link built here, not by CustomLayoutLink: the decoder is checked against the format, not its own encoder. */
        fun link(json: String): String = CustomLayoutLink.BASE + CustomLayoutLink.VERSION_MARKER + Base64.getUrlEncoder().withoutPadding().encodeToString(json.toByteArray())

        fun read(text: String): CustomLayout? = CustomLayoutLink.layout(text, tables)

        fun edited(
            base: String,
            script: LayoutScript,
        ): CustomLayout {
            val fresh = unchanged(base, script)
            val table = tables.baseTable(base, script)!!
            val layout = fresh.swapped(LayoutPlace.Key(0), LayoutPlace.Key(1), table).removed(LayoutPlace.Key(2))
            return tables.withCallouts(layout, layout.keys[0]!!, listOf("1", "2"))
        }
    }

    @Test
    fun `a link round-trips everything but the id`() {
        for ((base, script) in listOf("phahTaigi" to LayoutScript.TL, "qwerty" to LayoutScript.POJ, "moe2" to LayoutScript.TL, "tps" to LayoutScript.TL)) {
            val layout = edited(base, script)
            val url = CustomLayoutLink.url(layout)
            assertTrue(url.startsWith("https://taigikeyboard.tw/layout/#v1."))
            assertFalse(url.contains(layout.id))
            val imported = read(url)!!
            assertNotEquals(layout.id, imported.id)
            assertEquals(layout.copy(id = imported.id), imported)
        }
    }

    @Test
    fun `every iOS record reads`() {
        for (json in iosRecords) {
            val layout = read(link(json))
            assertNotNull(json, layout)
            val record = JSONObject(json)
            assertEquals(record.getString("base"), layout!!.base)
            assertEquals(record.getString("name"), layout.name)
            assertEquals(null, layout.keys[2])
            assertEquals(record.getJSONArray("keys").length(), layout.keys.size)
            assertFalse(layout.hasEmojiKey)
            assertEquals(record.getBoolean("isUniversal"), layout.isUniversal)
            assertEquals(listOf("1", "2"), layout.callouts[layout.keys[0]])
        }
    }

    @Test
    fun `the link is found inside other text`() {
        val link = link(iosRecords[0])
        assertNotNull(read("看這个 $link\n多謝"))
        // trace: only `BASE + #v1.` marks a link; an earlier bare `#v1.` is text.
        assertNotNull(read("issue #v1.2 → $link"))
    }

    @Test
    fun `the name loses hidden characters and a TPS script reads as TL`() {
        val longName = "名".repeat(100)
        val json =
            iosRecords
                .single { "\"iOS tps TL\"" in it }
                .replace(""""name":"iOS tps TL"""", """"name":"A\u202Eb\nc $longName"""")
                .replace(""""script":"tl"""", """"script":"poj"""")
        val layout = read(link(json))!!
        // trace: U+202E and \n dropped, the space kept, then the first 40 characters.
        assertEquals(("Abc $longName").take(CustomLayout.MAX_IMPORTED_NAME_LENGTH), layout.name)
        assertEquals(LayoutScript.TL, layout.script)
    }

    @Test
    fun `a name keeps whole characters at the cap`() {
        // trace: "o͘" = o + U+0358, one character of two code points; 40 of them keep all 80 code points.
        val name = "o͘".repeat(41)
        assertEquals("o͘".repeat(40), CustomLayout.importedName(name))
    }

    @Test
    fun `what cannot be shown is refused`() {
        val valid = iosRecords[0]
        val refused =
            listOf(
                "",
                "https://taigikeyboard.tw/layout/",
                link(valid).replace("#v1.", "#v2."),
                CustomLayoutLink.BASE + "#v1.not*base64",
                link("[]"),
                // A key no table offers.
                link(valid.replace(""""m"]""", """"☃"]""")),
                // A key twice.
                link(valid.replace(""""n","m"]""", """"m","m"]""")),
                link(valid.replace(""""base":"phahTaigi"""", """"base":"dvorak"""")),
                // A number that overflows a double, in a field the record reads: refused, no crash.
                link(valid.replace(""""hasEmojiKey":false""", """"hasEmojiKey":-1e999""")),
                // A field of the wrong type is not coerced (iOS `init(from:)` throws).
                link(valid.replace(""""hasEmojiKey":false""", """"hasEmojiKey":"false"""")),
                link(valid.replace(""""name":"iOS phahTaigi TL"""", """"name":123""")),
                link(valid.replace(""""callouts":{"?":["1","2"]}""", """"callouts":"x"""")),
                link(valid.replace(""""functionKeys":[""", """"functionKeys":"x","old":[""")),
                // Another host.
                "https://example.com/layout/#v1." + link(valid).substringAfter("#v1."),
                "a".repeat(CustomLayoutLink.MAX_LENGTH) + link(valid),
                // Not UTF-8.
                CustomLayoutLink.BASE + CustomLayoutLink.VERSION_MARKER + Base64.getUrlEncoder().withoutPadding().encodeToString(byteArrayOf(0xC3.toByte(), 0x28)),
            )
        for (text in refused) {
            assertNull(text, read(text))
        }
    }

    @Test
    fun `a malformed universal flag reads as the base's default, as on iOS`() {
        // trace: iOS `init(from:)` reads isUniversal with `try?` → default; phahTaigi shares its table → true.
        val json = iosRecords[0].replace(""""isUniversal":true""", """"isUniversal":"yes"""")
        assertTrue(read(link(json))!!.isUniversal)
    }

    @Test
    fun `only lists the editor could make are kept`() {
        val json =
            iosRecords[0].replace(
                """"callouts":{"?":["1","2"]}""",
                """"callouts":{"?":["1","https://x.example","a b","\u0007","\u202E","\u200B","a\u0301\u0301\u0301","\uE000","2"],"☃":["1"]}""",
            )
        val layout = read(link(json))!!
        // trace: `☃` is not on the board → dropped; `?` keeps the short plain entries (too long,
        // whitespace, control, bidi override, zero-width, combining pile of 4 code points, private use go).
        assertEquals(mapOf("?" to listOf("1", "2")), layout.callouts)
    }

    @Test
    fun `every character the editor offers is importable`() {
        val bases = KeyboardLayoutOptions.romanization.flatMap { listOf(it.key to LayoutScript.TL, it.key to LayoutScript.POJ) } + ("tps" to LayoutScript.TL)
        for ((base, script) in bases) {
            val layout = unchanged(base, script)
            val boardKeys = layout.keys.filterNotNull()
            val offered =
                boardKeys + tables.trayLetters(layout) + tables.traySymbols(layout) + tables.trayTpsCallouts(layout) +
                    tables.toneRows.flatten() + boardKeys.flatMap { tables.defaultCallouts(layout, it) }
            for (entry in offered) {
                assertTrue("$base ${script.inputMode}: $entry", CustomLayout.isImportableCallout(entry))
            }
        }
    }
}
