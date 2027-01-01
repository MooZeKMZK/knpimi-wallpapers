package pl.knpimi.swirl

import android.app.WallpaperManager
import android.content.ActivityNotFoundException
import android.content.ComponentName
import android.content.Intent
import android.os.Bundle
import android.view.MotionEvent
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Slider
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import java.util.Locale
import kotlin.math.roundToInt

private val SwirlColorScheme = darkColorScheme(
    primary = Color(0xFF9F64A6),
    secondary = Color(0xFF2E64AE),
    background = Color(0xFF0E1117),
    surface = Color(0xFF161B22),
)

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge(
            statusBarStyle = SystemBarStyle.dark(android.graphics.Color.TRANSPARENT),
            navigationBarStyle = SystemBarStyle.dark(android.graphics.Color.TRANSPARENT),
        )

        val configStore = ConfigStore.getInstance(applicationContext)
        configStore.reloadFromDisk()

        setContent {
            MaterialTheme(colorScheme = SwirlColorScheme) {
                Surface(
                    modifier = Modifier.fillMaxSize(),
                    color = MaterialTheme.colorScheme.background,
                ) {
                    SwirlSettingsScreen(configStore = configStore)
                }
            }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun SwirlSettingsScreen(configStore: ConfigStore) {
    val context = LocalContext.current
    val lifecycleOwner = LocalLifecycleOwner.current
    val config by configStore.configFlow.collectAsState()

    val powerStatusCache = remember(context) { PowerStatusCache(context) }
    val renderer = remember {
        SwirlEglRenderer(
            initialConfigToml = configStore.current().toTomlString(),
            onBatteryProvider = { powerStatusCache.isOnBatteryOrPowerSave() },
        )
    }

    LaunchedEffect(config) {
        renderer.updateConfig(config.toTomlString())
    }

    DisposableEffect(lifecycleOwner, renderer, configStore) {
        val observer = LifecycleEventObserver { _, event ->
            when (event) {
                Lifecycle.Event.ON_RESUME -> renderer.setOccluded(false)
                Lifecycle.Event.ON_PAUSE -> {
                    configStore.flushSync()
                    renderer.setOccluded(true)
                }
                else -> Unit
            }
        }
        lifecycleOwner.lifecycle.addObserver(observer)
        onDispose {
            lifecycleOwner.lifecycle.removeObserver(observer)
            configStore.flushSync()
            renderer.release()
        }
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .windowInsetsPadding(WindowInsets.safeDrawing)
            .padding(horizontal = 16.dp, vertical = 12.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Text(
            text = "KNPiMI Swirl Wallpaper",
            style = MaterialTheme.typography.headlineSmall,
        )

        LivePreviewSurface(
            renderer = renderer,
            modifier = Modifier
                .fillMaxWidth()
                .height(220.dp)
                .clip(RoundedCornerShape(16.dp)),
        )

        Column(
            modifier = Modifier
                .weight(1f)
                .verticalScroll(rememberScrollState()),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            SectionLabel("Palette Preset")
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                PalettePreset.entries.forEach { preset ->
                    FilterChip(
                        selected = config.palettePreset == preset,
                        onClick = { configStore.update(immediate = true) { it.copy(palettePreset = preset) } },
                        label = { Text(preset.label) },
                    )
                }
            }

            if (config.palettePreset == PalettePreset.CUSTOM) {
                CustomColorEditor(
                    label = "Color From",
                    hexValue = config.colorFrom,
                    onHexCommit = { hex, immediate ->
                        configStore.update(immediate = immediate) { it.copy(colorFrom = hex) }
                    },
                )
                CustomColorEditor(
                    label = "Color To",
                    hexValue = config.colorTo,
                    onHexCommit = { hex, immediate ->
                        configStore.update(immediate = immediate) { it.copy(colorTo = hex) }
                    },
                )
            }

            SectionLabel("Background Shape")
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                BackgroundShape.entries.forEach { shape ->
                    FilterChip(
                        selected = config.shape == shape,
                        onClick = { configStore.update(immediate = true) { it.copy(shape = shape) } },
                        label = { Text(shape.label) },
                    )
                }
            }

            HorizontalDivider()

            SectionLabel("Logo Brand")
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                LogoBrandSetting.entries.forEach { brand ->
                    FilterChip(
                        selected = config.logoBrand == brand,
                        onClick = { configStore.update(immediate = true) { it.copy(logoBrand = brand) } },
                        label = { Text(brand.label) },
                    )
                }
            }

            if (config.logoBrand != LogoBrandSetting.NONE) {
                SectionLabel("Logo Language")
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    LogoLanguage.entries.forEach { lang ->
                        FilterChip(
                            selected = config.logoLanguage == lang,
                            onClick = { configStore.update(immediate = true) { it.copy(logoLanguage = lang) } },
                            label = { Text(lang.label) },
                        )
                    }
                }

                SectionLabel("Logo Layout")
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    LogoLayout.entries.forEach { layout ->
                        FilterChip(
                            selected = config.logoLayout == layout,
                            onClick = { configStore.update(immediate = true) { it.copy(logoLayout = layout) } },
                            label = { Text(layout.label) },
                        )
                    }
                }

                SectionLabel("Logo Position")
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    LogoPosition.entries.forEach { pos ->
                        FilterChip(
                            selected = config.logoPosition == pos,
                            onClick = { configStore.update(immediate = true) { it.copy(logoPosition = pos) } },
                            label = { Text(pos.label) },
                        )
                    }
                }

                FloatSliderControl(
                    label = "Logo Scale",
                    value = config.logoScale,
                    range = SwirlDefaults.MIN_LOGO_SCALE..SwirlDefaults.MAX_LOGO_SCALE,
                    formattedValue = String.format(Locale.ROOT, "%.2f", config.logoScale),
                    onValueChange = { v -> configStore.update { it.copy(logoScale = v) } },
                )

                FloatSliderControl(
                    label = "Logo Opacity",
                    value = config.logoOpacity,
                    range = SwirlDefaults.MIN_LOGO_OPACITY..SwirlDefaults.MAX_LOGO_OPACITY,
                    formattedValue = String.format(Locale.ROOT, "%.2f", config.logoOpacity),
                    onValueChange = { v -> configStore.update { it.copy(logoOpacity = v) } },
                )

                SwitchControl(
                    label = "Pixelated Logo",
                    checked = config.logoPixelated,
                    onCheckedChange = { checked ->
                        configStore.update(immediate = true) { it.copy(logoPixelated = checked) }
                    },
                )
            }

            HorizontalDivider()

            IntSliderControl(
                label = "Pixel Size",
                value = config.pixelSize,
                range = SwirlDefaults.MIN_PIXEL_SIZE..SwirlDefaults.MAX_PIXEL_SIZE,
                steps = SwirlDefaults.MAX_PIXEL_SIZE - SwirlDefaults.MIN_PIXEL_SIZE - 1,
                onValueChange = { v -> configStore.update { it.copy(pixelSize = v) } },
            )

            IntSliderControl(
                label = "Max Internal Dimension",
                value = config.maxDim,
                range = SwirlDefaults.MIN_MAX_DIM..SwirlDefaults.MAX_MAX_DIM,
                steps = 0,
                suffix = "px",
                onValueChange = { v -> configStore.update { it.copy(maxDim = v) } },
            )

            FloatSliderControl(
                label = "Animation Speed",
                value = config.speed,
                range = SwirlDefaults.MIN_SPEED..SwirlDefaults.MAX_SPEED,
                formattedValue = String.format(Locale.ROOT, "%.2fx", config.speed),
                onValueChange = { v -> configStore.update { it.copy(speed = v) } },
            )

            SwitchControl(
                label = "Touch Orb",
                checked = config.orbEnabled,
                onCheckedChange = { checked ->
                    configStore.update(immediate = true) { it.copy(orbEnabled = checked) }
                },
            )

            HorizontalDivider()

            SectionLabel("FPS Mode")
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                FpsMode.entries.forEach { mode ->
                    FilterChip(
                        selected = config.fpsMode == mode,
                        onClick = { configStore.update(immediate = true) { it.copy(fpsMode = mode) } },
                        label = { Text(mode.label) },
                    )
                }
            }

            Spacer(modifier = Modifier.height(8.dp))
        }

        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            OutlinedButton(
                onClick = { configStore.resetToDefaults() },
                modifier = Modifier.weight(1f),
            ) {
                Text("Reset")
            }

            Button(
                onClick = { openLiveWallpaperPicker(context) },
                modifier = Modifier.weight(1.6f),
            ) {
                Text("Set as Wallpaper")
            }
        }
    }
}

@Composable
private fun LivePreviewSurface(
    renderer: SwirlEglRenderer,
    modifier: Modifier = Modifier,
) {
    AndroidView(
        modifier = modifier,
        factory = { viewContext ->
            SurfaceView(viewContext).apply {
                holder.addCallback(
                    object : SurfaceHolder.Callback {
                        override fun surfaceCreated(holder: SurfaceHolder) {
                            val frame = holder.surfaceFrame
                            renderer.attachSurface(
                                holder.surface,
                                frame.width().coerceAtLeast(0),
                                frame.height().coerceAtLeast(0),
                            )
                        }

                        override fun surfaceChanged(
                            holder: SurfaceHolder,
                            format: Int,
                            width: Int,
                            height: Int,
                        ) {
                            renderer.attachSurface(
                                holder.surface,
                                width.coerceAtLeast(0),
                                height.coerceAtLeast(0),
                            )
                        }

                        override fun surfaceDestroyed(holder: SurfaceHolder) {
                            renderer.detachSurface()
                        }
                    },
                )
                setOnTouchListener { v, event ->
                    when (event.actionMasked) {
                        MotionEvent.ACTION_DOWN -> v.parent?.requestDisallowInterceptTouchEvent(true)
                        MotionEvent.ACTION_UP -> v.performClick()
                    }
                    if (v.width > 0 && v.height > 0 &&
                        (event.actionMasked == MotionEvent.ACTION_DOWN ||
                            event.actionMasked == MotionEvent.ACTION_MOVE ||
                            event.actionMasked == MotionEvent.ACTION_UP)
                    ) {
                        val nx = (event.x / v.width.toFloat()).coerceIn(0f, 1f)
                        val ny = (event.y / v.height.toFloat()).coerceIn(0f, 1f)
                        renderer.onTouch(nx, ny)
                    }
                    true
                }
            }
        },
    )
}

@Composable
private fun SectionLabel(text: String) {
    Text(
        text = text,
        style = MaterialTheme.typography.titleSmall,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
    )
}

@Composable
private fun SwitchControl(
    label: String,
    checked: Boolean,
    onCheckedChange: (Boolean) -> Unit,
) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        Text(text = label, style = MaterialTheme.typography.bodyLarge)
        Switch(checked = checked, onCheckedChange = onCheckedChange)
    }
}

@Composable
private fun FloatSliderControl(
    label: String,
    value: Float,
    range: ClosedFloatingPointRange<Float>,
    formattedValue: String,
    onValueChange: (Float) -> Unit,
) {
    Column(modifier = Modifier.fillMaxWidth()) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Text(text = label, style = MaterialTheme.typography.bodyMedium)
            Text(text = formattedValue, style = MaterialTheme.typography.bodyMedium)
        }
        Slider(
            value = value.coerceIn(range.start, range.endInclusive),
            onValueChange = onValueChange,
            valueRange = range,
        )
    }
}

@Composable
private fun IntSliderControl(
    label: String,
    value: Int,
    range: IntRange,
    steps: Int,
    suffix: String = "",
    onValueChange: (Int) -> Unit,
) {
    Column(modifier = Modifier.fillMaxWidth()) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Text(text = label, style = MaterialTheme.typography.bodyMedium)
            Text(text = "$value$suffix", style = MaterialTheme.typography.bodyMedium)
        }
        Slider(
            value = value.coerceIn(range.first, range.last).toFloat(),
            onValueChange = { onValueChange(it.roundToInt().coerceIn(range.first, range.last)) },
            valueRange = range.first.toFloat()..range.last.toFloat(),
            steps = steps,
        )
    }
}

@Composable
private fun CustomColorEditor(
    label: String,
    hexValue: String,
    onHexCommit: (String, Boolean) -> Unit,
) {
    var hexDraft by remember(hexValue) { mutableStateOf(hexValue) }
    val parsedRgb = SwirlConfig.parseHexColorRgb(hexDraft)
    val effectiveRgb = parsedRgb ?: SwirlConfig.parseHexColorRgb(hexValue) ?: Triple(0, 0, 0)
    val swatchColor = Color(
        red = effectiveRgb.first,
        green = effectiveRgb.second,
        blue = effectiveRgb.third,
    )

    Column(
        modifier = Modifier.fillMaxWidth(),
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            modifier = Modifier.fillMaxWidth(),
        ) {
            Box(
                modifier = Modifier
                    .size(36.dp)
                    .clip(RoundedCornerShape(8.dp))
                    .background(swatchColor),
            )
            Spacer(modifier = Modifier.width(12.dp))
            OutlinedTextField(
                value = hexDraft,
                onValueChange = { input ->
                    hexDraft = input
                    if (SwirlConfig.isValidHexColor(input.trim())) {
                        onHexCommit(input.trim().lowercase(Locale.ROOT), true)
                    }
                },
                label = { Text(label) },
                singleLine = true,
                isError = parsedRgb == null,
                supportingText = if (parsedRgb == null) {
                    { Text("Expected #rrggbb") }
                } else {
                    null
                },
                modifier = Modifier.weight(1f),
            )
        }

        RgbChannelSlider(
            channelLabel = "R",
            value = effectiveRgb.first,
            onValueChange = { r ->
                val updated = SwirlConfig.formatHexRgb(r, effectiveRgb.second, effectiveRgb.third)
                hexDraft = updated
                onHexCommit(updated, false)
            },
        )
        RgbChannelSlider(
            channelLabel = "G",
            value = effectiveRgb.second,
            onValueChange = { g ->
                val updated = SwirlConfig.formatHexRgb(effectiveRgb.first, g, effectiveRgb.third)
                hexDraft = updated
                onHexCommit(updated, false)
            },
        )
        RgbChannelSlider(
            channelLabel = "B",
            value = effectiveRgb.third,
            onValueChange = { b ->
                val updated = SwirlConfig.formatHexRgb(effectiveRgb.first, effectiveRgb.second, b)
                hexDraft = updated
                onHexCommit(updated, false)
            },
        )
    }
}

@Composable
private fun RgbChannelSlider(
    channelLabel: String,
    value: Int,
    onValueChange: (Int) -> Unit,
) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text = "$channelLabel $value",
            style = MaterialTheme.typography.bodySmall,
            modifier = Modifier.width(44.dp),
        )
        Slider(
            value = value.coerceIn(0, 255).toFloat(),
            onValueChange = { onValueChange(it.roundToInt().coerceIn(0, 255)) },
            valueRange = 0f..255f,
            modifier = Modifier.weight(1f),
        )
    }
}

private fun openLiveWallpaperPicker(context: android.content.Context) {
    val changeIntent = Intent(WallpaperManager.ACTION_CHANGE_LIVE_WALLPAPER).apply {
        putExtra(
            WallpaperManager.EXTRA_LIVE_WALLPAPER_COMPONENT,
            ComponentName(context, SwirlWallpaperService::class.java),
        )
    }
    try {
        context.startActivity(changeIntent)
    } catch (_: ActivityNotFoundException) {
        try {
            context.startActivity(Intent(WallpaperManager.ACTION_LIVE_WALLPAPER_CHOOSER))
        } catch (_: ActivityNotFoundException) {
            Toast.makeText(
                context,
                "Live wallpaper picker is unavailable on this device.",
                Toast.LENGTH_SHORT,
            ).show()
        }
    }
}
