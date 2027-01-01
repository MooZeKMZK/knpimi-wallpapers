package pl.knpimi.swirl

import android.app.WallpaperManager
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.os.BatteryManager
import android.os.Bundle
import android.os.PowerManager
import android.os.SystemClock
import android.service.wallpaper.WallpaperService
import android.view.MotionEvent
import android.view.SurfaceHolder
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch

internal fun Context.queryOnBatteryOrPowerSave(): Boolean {
    val powerManager = getSystemService(PowerManager::class.java)
    if (powerManager?.isPowerSaveMode == true) {
        return true
    }
    val batteryStatus = registerReceiver(null, IntentFilter(Intent.ACTION_BATTERY_CHANGED))
    if (batteryStatus != null) {
        val plugged = batteryStatus.getIntExtra(BatteryManager.EXTRA_PLUGGED, -1)
        if (plugged >= 0) {
            return plugged == 0
        }
    }
    val batteryManager = getSystemService(BatteryManager::class.java)
    return batteryManager?.isCharging != true
}

internal class PowerStatusCache(context: Context) {
    private val appContext = context.applicationContext

    @Volatile
    private var lastPollElapsedMs = Long.MIN_VALUE

    @Volatile
    private var cachedOnBattery = false

    fun isOnBatteryOrPowerSave(): Boolean {
        val now = SystemClock.elapsedRealtime()
        val last = lastPollElapsedMs
        if (last != Long.MIN_VALUE && now - last in 0L until POWER_POLL_INTERVAL_MS) {
            return cachedOnBattery
        }
        val fresh = appContext.queryOnBatteryOrPowerSave()
        cachedOnBattery = fresh
        lastPollElapsedMs = now
        return fresh
    }

    companion object {
        private const val POWER_POLL_INTERVAL_MS = 2_000L
    }
}

class SwirlWallpaperService : WallpaperService() {
    override fun onCreateEngine(): Engine = SwirlEngine()

    private inner class SwirlEngine : Engine() {
        private lateinit var configStore: ConfigStore
        private lateinit var renderer: SwirlEglRenderer
        private var scope: CoroutineScope? = null
        private var surfaceWidth = 0
        private var surfaceHeight = 0

        override fun onCreate(surfaceHolder: SurfaceHolder) {
            super.onCreate(surfaceHolder)
            setTouchEventsEnabled(true)

            configStore = ConfigStore.getInstance(applicationContext)
            val initialConfig = configStore.reloadFromDisk()
            val powerStatusCache = PowerStatusCache(applicationContext)
            renderer = SwirlEglRenderer(
                initialConfigToml = initialConfig.toTomlString(),
                onBatteryProvider = { powerStatusCache.isOnBatteryOrPowerSave() },
            )
            renderer.start()

            val engineScope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
            scope = engineScope
            engineScope.launch {
                configStore.configFlow.collect { config ->
                    renderer.updateConfig(config.toTomlString())
                }
            }
        }

        override fun onSurfaceCreated(holder: SurfaceHolder) {
            super.onSurfaceCreated(holder)
            val frame = holder.surfaceFrame
            surfaceWidth = frame.width().coerceAtLeast(0)
            surfaceHeight = frame.height().coerceAtLeast(0)
            renderer.attachSurface(holder.surface, surfaceWidth, surfaceHeight)
        }

        override fun onSurfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {
            super.onSurfaceChanged(holder, format, width, height)
            surfaceWidth = width.coerceAtLeast(0)
            surfaceHeight = height.coerceAtLeast(0)
            renderer.attachSurface(holder.surface, surfaceWidth, surfaceHeight)
        }

        override fun onSurfaceDestroyed(holder: SurfaceHolder) {
            renderer.detachSurface()
            surfaceWidth = 0
            surfaceHeight = 0
            super.onSurfaceDestroyed(holder)
        }

        override fun onVisibilityChanged(visible: Boolean) {
            super.onVisibilityChanged(visible)
            if (visible) {
                configStore.reloadFromDisk()
            }
            renderer.setOccluded(!visible)
        }

        override fun onCommand(
            action: String?,
            x: Int,
            y: Int,
            z: Int,
            extras: Bundle?,
            resultRequested: Boolean,
        ): Bundle? {
            if (action == WallpaperManager.COMMAND_TAP &&
                ::renderer.isInitialized &&
                surfaceWidth > 0 &&
                surfaceHeight > 0
            ) {
                val nx = (x.toFloat() / surfaceWidth.toFloat()).coerceIn(0f, 1f)
                val ny = (y.toFloat() / surfaceHeight.toFloat()).coerceIn(0f, 1f)
                renderer.onTouch(nx, ny)
            }
            return super.onCommand(action, x, y, z, extras, resultRequested)
        }

        override fun onTouchEvent(event: MotionEvent) {
            val action = event.actionMasked
            if (surfaceWidth > 0 && surfaceHeight > 0 &&
                (action == MotionEvent.ACTION_DOWN ||
                    action == MotionEvent.ACTION_MOVE ||
                    action == MotionEvent.ACTION_UP)
            ) {
                val nx = (event.x / surfaceWidth.toFloat()).coerceIn(0f, 1f)
                val ny = (event.y / surfaceHeight.toFloat()).coerceIn(0f, 1f)
                renderer.onTouch(nx, ny)
            }
            super.onTouchEvent(event)
        }

        override fun onDestroy() {
            scope?.cancel()
            scope = null
            if (::renderer.isInitialized) {
                renderer.release()
            }
            super.onDestroy()
        }
    }
}
