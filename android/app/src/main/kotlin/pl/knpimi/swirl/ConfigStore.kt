package pl.knpimi.swirl

import android.content.Context
import java.io.File
import java.io.FileOutputStream
import java.nio.file.AtomicMoveNotSupportedException
import java.nio.file.Files
import java.nio.file.StandardCopyOption
import java.util.Locale
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.updateAndGet
import kotlinx.coroutines.launch

object SwirlDefaults {
    const val COLOR_FROM = "#9f64a6"
    const val COLOR_TO = "#2e64ae"

    const val MIN_LOGO_SCALE = 0.15f
    const val MAX_LOGO_SCALE = 0.75f
    const val DEFAULT_LOGO_SCALE = 0.38f

    const val MIN_LOGO_OPACITY = 0.1f
    const val MAX_LOGO_OPACITY = 1.0f
    const val DEFAULT_LOGO_OPACITY = 1.0f

    const val MIN_PIXEL_SIZE = 1
    const val MAX_PIXEL_SIZE = 12
    const val DEFAULT_PIXEL_SIZE = 4

    const val MIN_MAX_DIM = 160
    const val MAX_MAX_DIM = 1080
    const val DEFAULT_MAX_DIM = 640

    const val MIN_SPEED = 0.25f
    const val MAX_SPEED = 2.0f
    const val DEFAULT_SPEED = 1.0f
}

enum class PalettePreset(val tomlValue: String, val label: String) {
    KNPIMI("knpimi", "KNPiMI"),
    WEBDEV("webdev", "WebDev"),
    DATA_AI("data_ai", "Data&AI"),
    CYBERSEC("cybersec", "CyberSec"),
    OLED_DARK("oled_dark", "OLED Dark"),
    CUSTOM("custom", "Custom"),
    ;

    companion object {
        fun fromToml(value: String): PalettePreset? =
            when (value.trim().lowercase(Locale.ROOT)) {
                "knpimi" -> KNPIMI
                "webdev" -> WEBDEV
                "data_ai", "data-ai", "data&ai" -> DATA_AI
                "cybersec" -> CYBERSEC
                "oled_dark", "oled-dark", "oled dark" -> OLED_DARK
                "custom" -> CUSTOM
                else -> null
            }
    }
}

enum class BackgroundShape(val tomlValue: String, val label: String) {
    SWIRL("swirl", "Swirl"),
    SPIRAL("spiral", "Spiral"),
    WARPED("warped", "Warped"),
    MOIRE("moire", "Moire"),
    METABALLS("metaballs", "Metaballs"),
    AURORA("aurora", "Aurora"),
    ;

    companion object {
        fun fromToml(value: String): BackgroundShape? =
            when (value.trim().lowercase(Locale.ROOT)) {
                "swirl", "conic" -> SWIRL
                "spiral" -> SPIRAL
                "warped" -> WARPED
                "moire" -> MOIRE
                "metaballs" -> METABALLS
                "aurora" -> AURORA
                else -> null
            }
    }
}

enum class LogoBrandSetting(val tomlValue: String, val label: String) {
    AUTO("auto", "Auto"),
    KNPIMI("knpimi", "KNPiMI"),
    WEBDEV("webdev", "WebDev"),
    DATA_AI("data_ai", "Data&AI"),
    CYBERSEC("cybersec", "CyberSec"),
    NONE("none", "None"),
    ;

    companion object {
        fun fromToml(value: String): LogoBrandSetting? =
            when (value.trim().lowercase(Locale.ROOT)) {
                "auto" -> AUTO
                "knpimi" -> KNPIMI
                "webdev" -> WEBDEV
                "data_ai", "data-ai", "data&ai" -> DATA_AI
                "cybersec" -> CYBERSEC
                "none" -> NONE
                else -> null
            }
    }
}

enum class LogoLanguage(val tomlValue: String, val label: String) {
    PL("pl", "PL"),
    EN("en", "EN"),
    ;

    companion object {
        fun fromToml(value: String): LogoLanguage? =
            when (value.trim().lowercase(Locale.ROOT)) {
                "pl" -> PL
                "en" -> EN
                else -> null
            }
    }
}

enum class LogoLayout(val tomlValue: String, val label: String) {
    AUTO("auto", "Auto"),
    HORIZONTAL("horizontal", "Horizontal"),
    SYGNET("sygnet", "Sygnet"),
    ;

    companion object {
        fun fromToml(value: String): LogoLayout? =
            when (value.trim().lowercase(Locale.ROOT)) {
                "auto" -> AUTO
                "horizontal" -> HORIZONTAL
                "sygnet" -> SYGNET
                else -> null
            }
    }
}

enum class LogoPosition(val tomlValue: String, val label: String) {
    CENTER("center", "Center"),
    BOTTOM_RIGHT("bottom_right", "Bottom-Right"),
    BOTTOM_LEFT("bottom_left", "Bottom-Left"),
    TOP_RIGHT("top_right", "Top-Right"),
    TOP_LEFT("top_left", "Top-Left"),
    ;

    companion object {
        fun fromToml(value: String): LogoPosition? =
            when (value.trim().lowercase(Locale.ROOT)) {
                "center" -> CENTER
                "bottom_right", "bottom-right", "bottomright" -> BOTTOM_RIGHT
                "bottom_left", "bottom-left", "bottomleft" -> BOTTOM_LEFT
                "top_right", "top-right", "topright" -> TOP_RIGHT
                "top_left", "top-left", "topleft" -> TOP_LEFT
                else -> null
            }
    }
}

enum class FpsMode(val tomlValue: String, val label: String) {
    AUTO("auto", "Auto"),
    FPS_15("15", "15 FPS"),
    FPS_30("30", "30 FPS"),
    FPS_60("60", "60 FPS"),
    ;

    companion object {
        fun fromToml(value: String): FpsMode? =
            when (value.trim().lowercase(Locale.ROOT)) {
                "auto" -> AUTO
                "15" -> FPS_15
                "30" -> FPS_30
                "60" -> FPS_60
                else -> null
            }
    }
}

data class SwirlConfig(
    val palettePreset: PalettePreset = PalettePreset.KNPIMI,
    val shape: BackgroundShape = BackgroundShape.SWIRL,
    val colorFrom: String = SwirlDefaults.COLOR_FROM,
    val colorTo: String = SwirlDefaults.COLOR_TO,
    val logoBrand: LogoBrandSetting = LogoBrandSetting.AUTO,
    val logoLanguage: LogoLanguage = LogoLanguage.PL,
    val logoLayout: LogoLayout = LogoLayout.AUTO,
    val logoPosition: LogoPosition = LogoPosition.CENTER,
    val logoScale: Float = SwirlDefaults.DEFAULT_LOGO_SCALE,
    val logoOpacity: Float = SwirlDefaults.DEFAULT_LOGO_OPACITY,
    val logoPixelated: Boolean = false,
    val pixelSize: Int = SwirlDefaults.DEFAULT_PIXEL_SIZE,
    val maxDim: Int = SwirlDefaults.DEFAULT_MAX_DIM,
    val orbEnabled: Boolean = true,
    val speed: Float = SwirlDefaults.DEFAULT_SPEED,
    val fpsMode: FpsMode = FpsMode.AUTO,
) {
    fun clamped(): SwirlConfig =
        copy(
            colorFrom = normalizeHexOrDefault(colorFrom, SwirlDefaults.COLOR_FROM),
            colorTo = normalizeHexOrDefault(colorTo, SwirlDefaults.COLOR_TO),
            logoScale = clampFinite(
                logoScale,
                SwirlDefaults.MIN_LOGO_SCALE,
                SwirlDefaults.MAX_LOGO_SCALE,
                SwirlDefaults.DEFAULT_LOGO_SCALE,
            ),
            logoOpacity = clampFinite(
                logoOpacity,
                SwirlDefaults.MIN_LOGO_OPACITY,
                SwirlDefaults.MAX_LOGO_OPACITY,
                SwirlDefaults.DEFAULT_LOGO_OPACITY,
            ),
            pixelSize = pixelSize.coerceIn(SwirlDefaults.MIN_PIXEL_SIZE, SwirlDefaults.MAX_PIXEL_SIZE),
            maxDim = maxDim.coerceIn(SwirlDefaults.MIN_MAX_DIM, SwirlDefaults.MAX_MAX_DIM),
            speed = clampFinite(
                speed,
                SwirlDefaults.MIN_SPEED,
                SwirlDefaults.MAX_SPEED,
                SwirlDefaults.DEFAULT_SPEED,
            ),
        )

    fun toTomlString(): String {
        val safe = clamped()
        return buildString {
            append("palette_preset = \"").append(safe.palettePreset.tomlValue).append("\"\n")
            append("shape = \"").append(safe.shape.tomlValue).append("\"\n")
            append("color_from = \"").append(safe.colorFrom).append("\"\n")
            append("color_to = \"").append(safe.colorTo).append("\"\n")
            append("logo_brand = \"").append(safe.logoBrand.tomlValue).append("\"\n")
            append("logo_language = \"").append(safe.logoLanguage.tomlValue).append("\"\n")
            append("logo_layout = \"").append(safe.logoLayout.tomlValue).append("\"\n")
            append("logo_position = \"").append(safe.logoPosition.tomlValue).append("\"\n")
            append("logo_scale = ").append(formatTomlFloat(safe.logoScale)).append('\n')
            append("logo_opacity = ").append(formatTomlFloat(safe.logoOpacity)).append('\n')
            append("logo_pixelated = ").append(safe.logoPixelated).append('\n')
            append("pixel_size = ").append(safe.pixelSize).append('\n')
            append("max_dim = ").append(safe.maxDim).append('\n')
            append("orb_enabled = ").append(safe.orbEnabled).append('\n')
            append("speed = ").append(formatTomlFloat(safe.speed)).append('\n')
            append("fps_mode = \"").append(safe.fpsMode.tomlValue).append("\"\n")
        }
    }

    companion object {
        private val HEX_COLOR_REGEX = Regex("^#[0-9a-fA-F]{6}$")

        fun isValidHexColor(value: String): Boolean = HEX_COLOR_REGEX.matches(value)

        fun normalizeHexOrDefault(value: String, fallback: String): String {
            val trimmed = value.trim()
            return if (isValidHexColor(trimmed)) trimmed.lowercase(Locale.ROOT) else fallback
        }

        fun parseHexColorRgb(value: String): Triple<Int, Int, Int>? {
            val trimmed = value.trim()
            if (!isValidHexColor(trimmed)) return null
            val r = trimmed.substring(1, 3).toInt(16)
            val g = trimmed.substring(3, 5).toInt(16)
            val b = trimmed.substring(5, 7).toInt(16)
            return Triple(r, g, b)
        }

        fun formatHexRgb(r: Int, g: Int, b: Int): String =
            String.format(
                Locale.ROOT,
                "#%02x%02x%02x",
                r.coerceIn(0, 255),
                g.coerceIn(0, 255),
                b.coerceIn(0, 255),
            )

        fun fromToml(raw: String): SwirlConfig {
            var cfg = SwirlConfig()
            for (line in raw.lineSequence()) {
                val stripped = stripTomlComment(line).trim()
                if (stripped.isEmpty()) continue
                val eq = stripped.indexOf('=')
                if (eq <= 0) continue
                val key = stripped.substring(0, eq).trim()
                val rawValue = stripped.substring(eq + 1).trim()
                val unquoted = unquoteTomlString(rawValue)

                cfg = when (key) {
                    "palette_preset" -> {
                        val parsed = unquoted?.let(PalettePreset::fromToml)
                        if (parsed != null) cfg.copy(palettePreset = parsed) else cfg
                    }
                    "shape" -> {
                        val parsed = unquoted?.let(BackgroundShape::fromToml)
                        if (parsed != null) cfg.copy(shape = parsed) else cfg
                    }
                    "color_from" -> {
                        if (unquoted != null && isValidHexColor(unquoted.trim())) {
                            cfg.copy(colorFrom = unquoted.trim().lowercase(Locale.ROOT))
                        } else {
                            cfg
                        }
                    }
                    "color_to" -> {
                        if (unquoted != null && isValidHexColor(unquoted.trim())) {
                            cfg.copy(colorTo = unquoted.trim().lowercase(Locale.ROOT))
                        } else {
                            cfg
                        }
                    }
                    "logo_brand" -> {
                        val parsed = unquoted?.let(LogoBrandSetting::fromToml)
                        if (parsed != null) cfg.copy(logoBrand = parsed) else cfg
                    }
                    "logo_language" -> {
                        val parsed = unquoted?.let(LogoLanguage::fromToml)
                        if (parsed != null) cfg.copy(logoLanguage = parsed) else cfg
                    }
                    "logo_layout" -> {
                        val parsed = unquoted?.let(LogoLayout::fromToml)
                        if (parsed != null) cfg.copy(logoLayout = parsed) else cfg
                    }
                    "logo_position" -> {
                        val parsed = unquoted?.let(LogoPosition::fromToml)
                        if (parsed != null) cfg.copy(logoPosition = parsed) else cfg
                    }
                    "logo_scale" -> {
                        val parsed = parseTomlFloat(rawValue)
                        if (parsed != null) cfg.copy(logoScale = parsed) else cfg
                    }
                    "logo_opacity" -> {
                        val parsed = parseTomlFloat(rawValue)
                        if (parsed != null) cfg.copy(logoOpacity = parsed) else cfg
                    }
                    "logo_pixelated" -> {
                        val parsed = rawValue.toBooleanStrictOrNull()
                        if (parsed != null) cfg.copy(logoPixelated = parsed) else cfg
                    }
                    "pixel_size" -> {
                        val parsed = rawValue.toIntOrNull()
                        if (parsed != null) cfg.copy(pixelSize = parsed) else cfg
                    }
                    "max_dim" -> {
                        val parsed = rawValue.toIntOrNull()
                        if (parsed != null) cfg.copy(maxDim = parsed) else cfg
                    }
                    "orb_enabled" -> {
                        val parsed = rawValue.toBooleanStrictOrNull()
                        if (parsed != null) cfg.copy(orbEnabled = parsed) else cfg
                    }
                    "speed" -> {
                        val parsed = parseTomlFloat(rawValue)
                        if (parsed != null) cfg.copy(speed = parsed) else cfg
                    }
                    "fps_mode" -> {
                        val token = unquoted ?: rawValue
                        val parsed = FpsMode.fromToml(token)
                        if (parsed != null) cfg.copy(fpsMode = parsed) else cfg
                    }
                    else -> cfg
                }
            }
            return cfg.clamped()
        }

        private fun clampFinite(value: Float, min: Float, max: Float, default: Float): Float =
            if (value.isFinite()) value.coerceIn(min, max) else default

        private fun formatTomlFloat(value: Float): String {
            val safe = if (value.isFinite()) value else 0f
            val trimmed = String.format(Locale.ROOT, "%.4f", safe).trimEnd('0').trimEnd('.')
            val normalized = if (trimmed == "-0" || trimmed.isEmpty()) "0" else trimmed
            return if (normalized.contains('.')) normalized else "$normalized.0"
        }

        private fun parseTomlFloat(rawValue: String): Float? =
            when (rawValue.lowercase(Locale.ROOT)) {
                "nan", "+nan", "-nan" -> Float.NaN
                "inf", "+inf" -> Float.POSITIVE_INFINITY
                "-inf" -> Float.NEGATIVE_INFINITY
                else -> rawValue.toFloatOrNull()
            }

        private fun unquoteTomlString(rawValue: String): String? {
            if (rawValue.length < 2) return null
            val first = rawValue.first()
            val last = rawValue.last()
            if (first == '"' && last == '"') {
                return rawValue.substring(1, rawValue.length - 1)
                    .replace("\\\"", "\"")
                    .replace("\\\\", "\\")
            }
            if (first == '\'' && last == '\'') {
                return rawValue.substring(1, rawValue.length - 1)
            }
            return null
        }

        private fun stripTomlComment(line: String): String {
            var inDoubleQuote = false
            var inSingleQuote = false
            var escaped = false
            for (i in line.indices) {
                val c = line[i]
                if (inDoubleQuote) {
                    if (escaped) {
                        escaped = false
                    } else if (c == '\\') {
                        escaped = true
                    } else if (c == '"') {
                        inDoubleQuote = false
                    }
                } else if (inSingleQuote) {
                    if (c == '\'') {
                        inSingleQuote = false
                    }
                } else {
                    when (c) {
                        '"' -> inDoubleQuote = true
                        '\'' -> inSingleQuote = true
                        '#' -> return line.substring(0, i)
                    }
                }
            }
            return line
        }
    }
}

class ConfigStore(private val configFile: File) {
    private val mutableConfig = MutableStateFlow(loadInitial())
    private val ioScope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val persistLock = Any()
    private val fileWriteLock = Any()
    private var pendingPersistJob: Job? = null
    private var currentGeneration = 0L
    private var persistedGeneration = 0L

    val configFlow: StateFlow<SwirlConfig> = mutableConfig.asStateFlow()

    fun current(): SwirlConfig = mutableConfig.value

    fun reloadFromDisk(): SwirlConfig {
        synchronized(persistLock) {
            if (persistedGeneration < currentGeneration) {
                return mutableConfig.value
            }
        }
        val loaded = readFromFile(configFile)
        synchronized(persistLock) {
            if (persistedGeneration >= currentGeneration) {
                mutableConfig.value = loaded
            }
            return mutableConfig.value
        }
    }

    fun update(immediate: Boolean = false, transform: (SwirlConfig) -> SwirlConfig): SwirlConfig {
        val next = mutableConfig.updateAndGet { current -> transform(current).clamped() }
        schedulePersist(immediate = immediate)
        return next
    }

    fun save(config: SwirlConfig, immediate: Boolean = true) {
        val safe = config.clamped()
        mutableConfig.value = safe
        schedulePersist(immediate = immediate)
    }

    fun resetToDefaults(): SwirlConfig = update(immediate = true) { SwirlConfig() }

    fun flushSync() {
        val hasPending = synchronized(persistLock) {
            pendingPersistJob?.cancel()
            pendingPersistJob = null
            persistedGeneration < currentGeneration
        }
        if (hasPending) {
            flushPendingWrite()
        }
    }

    private fun schedulePersist(immediate: Boolean) {
        synchronized(persistLock) {
            currentGeneration += 1L
            pendingPersistJob?.cancel()
            pendingPersistJob = ioScope.launch {
                if (!immediate) {
                    delay(PERSIST_DEBOUNCE_MS)
                }
                flushPendingWrite()
            }
        }
    }

    private fun flushPendingWrite() {
        synchronized(fileWriteLock) {
            while (true) {
                val snapshotGen: Long
                val snapshotCfg: SwirlConfig
                synchronized(persistLock) {
                    if (persistedGeneration >= currentGeneration) {
                        return
                    }
                    snapshotGen = currentGeneration
                    snapshotCfg = mutableConfig.value
                }
                try {
                    writeAtomic(configFile, snapshotCfg.toTomlString())
                    synchronized(persistLock) {
                        if (snapshotGen > persistedGeneration) {
                            persistedGeneration = snapshotGen
                        }
                    }
                } catch (_: Exception) {
                    // Leave persistedGeneration behind so a later save/flush retries.
                    return
                }
            }
        }
    }

    private fun loadInitial(): SwirlConfig = readFromFile(configFile)

    companion object {
        const val CONFIG_FILE_NAME = "config.toml"
        const val PERSIST_DEBOUNCE_MS = 150L

        @Volatile
        private var instance: ConfigStore? = null

        fun getInstance(context: Context): ConfigStore =
            instance ?: synchronized(this) {
                instance ?: ConfigStore(File(context.applicationContext.filesDir, CONFIG_FILE_NAME))
                    .also { instance = it }
            }

        private fun readFromFile(file: File): SwirlConfig {
            if (!file.exists()) return SwirlConfig()
            return try {
                SwirlConfig.fromToml(file.readText(Charsets.UTF_8))
            } catch (_: Exception) {
                SwirlConfig()
            }
        }

        private fun writeAtomic(file: File, contents: String) {
            val parent = file.parentFile ?: File(".")
            if (!parent.exists()) {
                parent.mkdirs()
            }
            val tmpFile = File(parent, ".${file.name}.tmp.${System.nanoTime()}")
            try {
                FileOutputStream(tmpFile).use { fos ->
                    fos.write(contents.toByteArray(Charsets.UTF_8))
                    fos.flush()
                    fos.fd.sync()
                }
                try {
                    Files.move(
                        tmpFile.toPath(),
                        file.toPath(),
                        StandardCopyOption.REPLACE_EXISTING,
                        StandardCopyOption.ATOMIC_MOVE,
                    )
                } catch (_: AtomicMoveNotSupportedException) {
                    Files.move(
                        tmpFile.toPath(),
                        file.toPath(),
                        StandardCopyOption.REPLACE_EXISTING,
                    )
                }
            } catch (e: Exception) {
                tmpFile.delete()
                throw e
            }
        }
    }
}
