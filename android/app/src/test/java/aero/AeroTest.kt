package aero

import java.io.File
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

class AeroTest {
    @Test fun `hosts are read from addresses`() {
        assertEquals("www.example.com", hostOf("https://me:pw@www.Example.com:8080/a?b#c"))
        assertEquals("example.com", hostOf("http://example.com?x=https://other.test/"))
        assertEquals("", hostOf("about:blank"))
        assertEquals("example.com", shortHost("https://www.example.com/a"))
    }

    @Test fun `lines of the lists are read like on the computer`() {
        assertEquals("bad.example.com", Guard.entry("bad.example.com"))
        assertEquals("bad.example.com", Guard.entry("||bad.example.com^\$all"))
        assertEquals("example.com/login/a", Guard.entry("||www.example.com/Login/A/^\$all"))
        assertEquals("example.com/a?b=c", Guard.entry("||example.com/a?b=c^\$all"))
        for (no in listOf("", "! comment", "# comment", "[Adblock]", "@@||fine.com^", "localhost", "||a*.com^")) assertNull(no, Guard.entry(no))
    }

    @Test fun `bad sites are found and their neighbours are not`() {
        val dir = File(System.getProperty("java.io.tmpdir"), "aero-guard-${System.nanoTime()}").apply { mkdirs() }
        val bad = List(5000) { "bad$it.example" } + "shared.example/evil/page" + "shared.example"
        Guard.write(dir.resolve("phishing.bin"), LongArray(bad.size) { Guard.fingerprint(bad[it]) })
        val guard = Guard(dir, setOf("shared.example"))
        for (i in 0 until 5000 step 7) assertEquals(Danger.Phishing, guard.check("https://login.bad$i.example/x"))
        assertNull(guard.check("https://bad5000.example/"))
        assertNull(guard.check("https://shared.example/"))
        assertEquals(Danger.Phishing, guard.check("https://www.shared.example/Evil/Page/deeper?a=1"))
        guard.allow("https://bad1.example/")
        assertNull(guard.check("https://bad1.example/again"))
        assertEquals(Danger.Malware, guard.check("http://testsafebrowsing.appspot.com/s/malware.html"))
        dir.deleteRecursively()
    }

    @Test fun `only newer versions are offered`() {
        assertTrue(Updates.newer("0.2.0", "0.1.9"))
        assertTrue(Updates.newer("0.10.0", "0.9.0"))
        assertFalse(Updates.newer("0.1.0", "0.1.0"))
        assertFalse(Updates.newer("0.1.0", "0.1.1"))
        val json = JSONObject("""{"version":"0.2.0","files":{"arm64-v8a":{"url":"https://a/b.apk","sha256":"00"}}}""")
        assertEquals("https://a/b.apk", Updates.read(json, listOf("arm64-v8a", "armeabi-v7a"))!!.url)
        assertNull(Updates.read(json, listOf("x86_64")))
    }

    @Test fun `an extension of the store is read`() {
        val o = Extensions.offer(JSONObject("""{"guid":"a@b","name":{"en-US":"Name","tr":null,"_default":"en-US"},"summary":{"en-US":"<b>Good</b>"},"average_daily_users":5,
            "promoted":[{"category":"recommended","apps":["android"]}],"icon_url":"i","current_version":{"file":{"url":"https://x/a.xpi"}}}"""))
        assertEquals("Name", o.name); assertEquals("Good", o.summary); assertTrue(o.recommended); assertEquals("https://x/a.xpi", o.file)
    }
}
