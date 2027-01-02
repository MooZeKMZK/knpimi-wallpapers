package pl.knpimi.swirl

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ConfigStoreTest {
    @Test
    fun roundTripAllSixteenKeys() {
        val original = SwirlConfig(
            palettePreset = PalettePreset.CUSTOM,
            shape = BackgroundShape.AURORA,
            colorFrom = "#12ab34",
            colorTo = "#fedcba",
            logoBrand = LogoBrandSetting.CYBERSEC,
            logoLanguage = LogoLanguage.EN,
            logoLayout = LogoLayout.SYGNET,
            logoPosition = LogoPosition.TOP_LEFT,
            logoScale = 0.55f,
            logoOpacity = 0.75f,
            logoPixelated = true,
            pixelSize = 8,
            maxDim = 480,
            orbEnabled = false,
            speed = 1.5f,
            fpsMode = FpsMode.FPS_30,
        )

        val toml = original.toTomlString()
        val lines = toml.trimEnd().lines()
        assertEquals(16, lines.size)
        val keys = lines.map { it.substringBefore('=').trim() }
        assertEquals(
            listOf(
                "palette_preset",
                "shape",
                "color_from",
                "color_to",
                "logo_brand",
                "logo_language",
                "logo_layout",
                "logo_position",
                "logo_scale",
                "logo_opacity",
                "logo_pixelated",
                "pixel_size",
                "max_dim",
                "orb_enabled",
                "speed",
                "fps_mode",
            ),
            keys,
        )

        val parsed = SwirlConfig.fromToml(toml)
        assertEquals(original, parsed)
    }

    @Test
    fun parsesAllBackgroundShapesAndLegacyFallback() {
        assertEquals(BackgroundShape.SWIRL, SwirlConfig.fromToml("shape = \"conic\"").shape)
        for (shape in BackgroundShape.entries) {
            val parsed = SwirlConfig.fromToml("shape = \"${shape.tomlValue}\"")
            assertEquals(shape, parsed.shape)
        }
        assertEquals(BackgroundShape.SWIRL, SwirlConfig.fromToml("shape = \"unknown\"").shape)
        assertEquals(BackgroundShape.SWIRL, SwirlConfig.fromToml("palette_preset = \"cybersec\"").shape)
    }

    @Test
    fun clampsOutOfRangeAndRejectsInvalidColors() {
        val toml = """
            palette_preset = "oled_dark"
            color_from = "#zzzzzz"
            color_to = "not-a-color"
            logo_scale = 0.01
            logo_opacity = 2.5
            pixel_size = 99
            max_dim = 10
            speed = 9.0
            fps_mode = 60 # inline comment
            unknown_key = "ignored"
        """.trimIndent()

        val parsed = SwirlConfig.fromToml(toml)
        assertEquals(PalettePreset.OLED_DARK, parsed.palettePreset)
        assertEquals(SwirlDefaults.COLOR_FROM, parsed.colorFrom)
        assertEquals(SwirlDefaults.COLOR_TO, parsed.colorTo)
        assertEquals(SwirlDefaults.MIN_LOGO_SCALE, parsed.logoScale, 1e-6f)
        assertEquals(SwirlDefaults.MAX_LOGO_OPACITY, parsed.logoOpacity, 1e-6f)
        assertEquals(SwirlDefaults.MAX_PIXEL_SIZE, parsed.pixelSize)
        assertEquals(SwirlDefaults.MIN_MAX_DIM, parsed.maxDim)
        assertEquals(SwirlDefaults.MAX_SPEED, parsed.speed, 1e-6f)
        assertEquals(FpsMode.FPS_60, parsed.fpsMode)
    }

    @Test
    fun handlesNonFiniteFloatsAndHexHelpers() {
        val parsed = SwirlConfig.fromToml(
            """
            logo_scale = nan
            logo_opacity = inf
            speed = -inf
            color_from = "#9F64A6"
            color_to = "#2E64AE" # trailing comment preserves quoted #
            """.trimIndent(),
        )
        assertEquals(SwirlDefaults.DEFAULT_LOGO_SCALE, parsed.logoScale, 1e-6f)
        assertEquals(SwirlDefaults.DEFAULT_LOGO_OPACITY, parsed.logoOpacity, 1e-6f)
        assertEquals(SwirlDefaults.DEFAULT_SPEED, parsed.speed, 1e-6f)
        assertEquals("#9f64a6", parsed.colorFrom)
        assertEquals("#2e64ae", parsed.colorTo)

        assertTrue(SwirlConfig.isValidHexColor("#a1B2c3"))
        assertFalse(SwirlConfig.isValidHexColor("#123"))
        assertFalse(SwirlConfig.isValidHexColor("a1b2c3"))
        assertEquals(Triple(0x9f, 0x64, 0xa6), SwirlConfig.parseHexColorRgb("#9f64a6"))
        assertNull(SwirlConfig.parseHexColorRgb("#zzzzzz"))
        assertEquals("#00ff7f", SwirlConfig.formatHexRgb(-5, 300, 127))
    }

    @Test
    fun defaultConfigSerializesCleanly() {
        val defaults = SwirlConfig()
        val toml = defaults.toTomlString()
        assertTrue(toml.contains("shape = \"swirl\"\n"))
        assertTrue(toml.contains("logo_scale = 0.38\n"))
        assertTrue(toml.contains("logo_opacity = 1.0\n"))
        assertTrue(toml.contains("speed = 1.0\n"))
        assertEquals(defaults, SwirlConfig.fromToml(toml))
        assertEquals(defaults, SwirlConfig.fromToml(""))
    }
}
