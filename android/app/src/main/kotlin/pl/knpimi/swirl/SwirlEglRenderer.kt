package pl.knpimi.swirl

import android.opengl.EGL14
import android.opengl.EGLConfig
import android.opengl.EGLContext
import android.opengl.EGLDisplay
import android.opengl.EGLExt
import android.opengl.EGLSurface
import android.view.Surface
import java.util.concurrent.locks.ReentrantLock
import kotlin.concurrent.withLock

class SwirlEglRenderer(
    initialConfigToml: String,
    private val onBatteryProvider: () -> Boolean,
) {
    private val lock = ReentrantLock()
    private val cond = lock.newCondition()

    private var renderThread: Thread? = null
    private var shutdown = false

    private var pendingSurface: Surface? = null
    private var pendingWidth = 0
    private var pendingHeight = 0
    private var pendingResize = false
    private var attachSeq = 0L
    private var detachRequestSeq = 0L
    private var detachCompletedSeq = 0L

    private var currentConfigToml = initialConfigToml
    private var pendingConfigToml: String? = null

    private var occluded = false
    private var lastTargetFps = -1
    private var hasPendingTouch = false
    private var pendingTouchX = 0.5f
    private var pendingTouchY = 0.5f

    fun start() {
        lock.withLock {
            if (shutdown || renderThread != null) return
            val thread = Thread(::renderLoop, "SwirlEglRenderer")
            thread.isDaemon = true
            renderThread = thread
            thread.start()
        }
    }

    fun attachSurface(surface: Surface, width: Int, height: Int) {
        lock.withLock {
            if (shutdown) return
            if (renderThread == null) {
                val thread = Thread(::renderLoop, "SwirlEglRenderer")
                thread.isDaemon = true
                renderThread = thread
                thread.start()
            }
            if (pendingSurface === surface) {
                if (width != pendingWidth || height != pendingHeight) {
                    pendingWidth = width.coerceAtLeast(0)
                    pendingHeight = height.coerceAtLeast(0)
                    pendingResize = true
                }
            } else {
                pendingSurface = surface
                pendingWidth = width.coerceAtLeast(0)
                pendingHeight = height.coerceAtLeast(0)
                pendingResize = true
            }
            attachSeq += 1
            cond.signalAll()
        }
    }

    fun resize(width: Int, height: Int) {
        lock.withLock {
            pendingWidth = width.coerceAtLeast(0)
            pendingHeight = height.coerceAtLeast(0)
            pendingResize = true
            cond.signalAll()
        }
    }

    fun detachSurface() {
        val currentThread = Thread.currentThread()
        lock.withLock {
            if (currentThread === renderThread) return
            pendingSurface = null
            pendingWidth = 0
            pendingHeight = 0
            pendingResize = false
            detachRequestSeq += 1
            val targetSeq = detachRequestSeq
            cond.signalAll()
            val deadlineNanos = System.nanoTime() + TEARDOWN_TIMEOUT_NANOS
            while (renderThread?.isAlive == true && detachCompletedSeq < targetSeq) {
                val remaining = deadlineNanos - System.nanoTime()
                if (remaining <= 0L) break
                cond.awaitNanos(remaining)
            }
        }
    }

    fun updateConfig(configToml: String) {
        lock.withLock {
            currentConfigToml = configToml
            pendingConfigToml = configToml
            cond.signalAll()
        }
    }

    fun setOccluded(isOccluded: Boolean) {
        lock.withLock {
            if (occluded != isOccluded) {
                occluded = isOccluded
                cond.signalAll()
            }
        }
    }

    fun onTouch(nx: Float, ny: Float) {
        lock.withLock {
            pendingTouchX = nx.coerceIn(0f, 1f)
            pendingTouchY = ny.coerceIn(0f, 1f)
            hasPendingTouch = true
            if (lastTargetFps < 30) {
                cond.signalAll()
            }
        }
    }

    fun release() {
        val threadToJoin: Thread?
        lock.withLock {
            shutdown = true
            pendingSurface = null
            pendingWidth = 0
            pendingHeight = 0
            detachRequestSeq += 1
            threadToJoin = renderThread
            cond.signalAll()
        }
        if (threadToJoin != null && Thread.currentThread() !== threadToJoin) {
            try {
                threadToJoin.join(TEARDOWN_TIMEOUT_NANOS / 1_000_000L)
            } catch (_: InterruptedException) {
                Thread.currentThread().interrupt()
            }
        }
        lock.withLock {
            if (renderThread === threadToJoin) {
                renderThread = null
            }
        }
    }

    private fun renderLoop() {
        var eglDisplay: EGLDisplay = EGL14.EGL_NO_DISPLAY
        var eglContext: EGLContext = EGL14.EGL_NO_CONTEXT
        var eglSurface: EGLSurface = EGL14.EGL_NO_SURFACE
        var attachedSurface: Surface? = null
        var retrySurface: Surface? = null
        var setupAttempts = 0
        var nextRetryNanos = 0L
        var seenAttachSeq = 0L
        var wasOccluded = false
        var nativeHandle = 0L
        var lastFrameRateFps = -1
        var lastFrameNanos = 0L
        var touchWokeThisIdle = false

        fun updateLastTargetFps(fps: Int) {
            lock.withLock {
                lastTargetFps = fps
            }
        }

        fun resetRetryState() {
            retrySurface = null
            setupAttempts = 0
            nextRetryNanos = 0L
        }

        fun teardownSurface() {
            if (nativeHandle != 0L) {
                if (eglDisplay != EGL14.EGL_NO_DISPLAY &&
                    eglContext != EGL14.EGL_NO_CONTEXT &&
                    eglSurface != EGL14.EGL_NO_SURFACE
                ) {
                    EGL14.eglMakeCurrent(eglDisplay, eglSurface, eglSurface, eglContext)
                }
                NativeBridge.nativeDestroy(nativeHandle)
                nativeHandle = 0L
            }
            if (eglDisplay != EGL14.EGL_NO_DISPLAY) {
                EGL14.eglMakeCurrent(
                    eglDisplay,
                    EGL14.EGL_NO_SURFACE,
                    EGL14.EGL_NO_SURFACE,
                    EGL14.EGL_NO_CONTEXT,
                )
                if (eglSurface != EGL14.EGL_NO_SURFACE) {
                    EGL14.eglDestroySurface(eglDisplay, eglSurface)
                    eglSurface = EGL14.EGL_NO_SURFACE
                }
                if (eglContext != EGL14.EGL_NO_CONTEXT) {
                    EGL14.eglDestroyContext(eglDisplay, eglContext)
                    eglContext = EGL14.EGL_NO_CONTEXT
                }
                EGL14.eglTerminate(eglDisplay)
                eglDisplay = EGL14.EGL_NO_DISPLAY
            }
            attachedSurface = null
            lastFrameRateFps = -1
            lastFrameNanos = 0L
            touchWokeThisIdle = false
            updateLastTargetFps(-1)
        }

        fun setupSurface(
            surface: Surface,
            width: Int,
            height: Int,
            configToml: String,
            isOccluded: Boolean,
        ): Boolean {
            if (!surface.isValid || width <= 0 || height <= 0) {
                return false
            }

            val display = EGL14.eglGetDisplay(EGL14.EGL_DEFAULT_DISPLAY)
            if (display == EGL14.EGL_NO_DISPLAY) {
                return false
            }
            val version = IntArray(2)
            if (!EGL14.eglInitialize(display, version, 0, version, 1)) {
                return false
            }
            eglDisplay = display

            val configAttribs = intArrayOf(
                EGL14.EGL_RENDERABLE_TYPE, EGLExt.EGL_OPENGL_ES3_BIT_KHR,
                EGL14.EGL_SURFACE_TYPE, EGL14.EGL_WINDOW_BIT,
                EGL14.EGL_RED_SIZE, 8,
                EGL14.EGL_GREEN_SIZE, 8,
                EGL14.EGL_BLUE_SIZE, 8,
                EGL14.EGL_ALPHA_SIZE, 8,
                EGL14.EGL_NONE,
            )
            val configs = arrayOfNulls<EGLConfig>(1)
            val numConfigs = IntArray(1)
            if (!EGL14.eglChooseConfig(display, configAttribs, 0, configs, 0, 1, numConfigs, 0) ||
                numConfigs[0] <= 0
            ) {
                teardownSurface()
                return false
            }
            val config = configs[0] ?: run {
                teardownSurface()
                return false
            }

            val contextAttribs = intArrayOf(
                EGL14.EGL_CONTEXT_CLIENT_VERSION, 3,
                EGL14.EGL_NONE,
            )
            val context = EGL14.eglCreateContext(display, config, EGL14.EGL_NO_CONTEXT, contextAttribs, 0)
            if (context == EGL14.EGL_NO_CONTEXT) {
                teardownSurface()
                return false
            }
            eglContext = context

            val surfaceAttribs = intArrayOf(EGL14.EGL_NONE)
            val windowSurface = try {
                EGL14.eglCreateWindowSurface(display, config, surface, surfaceAttribs, 0)
            } catch (_: IllegalArgumentException) {
                EGL14.EGL_NO_SURFACE
            }
            if (windowSurface == EGL14.EGL_NO_SURFACE) {
                teardownSurface()
                return false
            }
            eglSurface = windowSurface

            if (!EGL14.eglMakeCurrent(display, windowSurface, windowSurface, context)) {
                teardownSurface()
                return false
            }
            EGL14.eglSwapInterval(display, 1)

            val handle = NativeBridge.nativeCreate(configToml)
            if (handle == 0L) {
                teardownSurface()
                return false
            }
            nativeHandle = handle
            attachedSurface = surface
            NativeBridge.nativeResize(handle, width, height)
            NativeBridge.nativeSetOccluded(handle, isOccluded)
            return true
        }

        try {
            while (true) {
                var shouldShutdown = false
                var targetSurface: Surface?
                var targetWidth: Int
                var targetHeight: Int
                var resizeNeeded: Boolean
                var currentAttachSeq: Long
                var detachSeq: Long
                var configUpdate: String?
                var configForCreate: String
                var isOccluded: Boolean
                var touchPending: Boolean
                var touchX: Float
                var touchY: Float

                lock.withLock {
                    shouldShutdown = shutdown
                    targetSurface = pendingSurface
                    targetWidth = pendingWidth
                    targetHeight = pendingHeight
                    resizeNeeded = pendingResize
                    pendingResize = false
                    currentAttachSeq = attachSeq
                    detachSeq = detachRequestSeq
                    configUpdate = pendingConfigToml
                    pendingConfigToml = null
                    configForCreate = currentConfigToml
                    isOccluded = occluded
                    touchPending = hasPendingTouch
                    touchX = pendingTouchX
                    touchY = pendingTouchY
                    hasPendingTouch = false
                }

                if (shouldShutdown) {
                    break
                }

                val visibilityRestored = wasOccluded && !isOccluded
                wasOccluded = isOccluded
                val newAttach = currentAttachSeq != seenAttachSeq
                if (newAttach) {
                    seenAttachSeq = currentAttachSeq
                }

                if (newAttach || resizeNeeded || visibilityRestored || configUpdate != null) {
                    resetRetryState()
                }
                if (configUpdate != null) {
                    touchWokeThisIdle = false
                }

                if (targetSurface !== attachedSurface || detachSeq > detachCompletedSeq) {
                    teardownSurface()
                    val candidateSurface = targetSurface
                    if (candidateSurface == null) {
                        resetRetryState()
                    }
                    lock.withLock {
                        if (detachSeq > detachCompletedSeq) {
                            detachCompletedSeq = detachSeq
                            cond.signalAll()
                        }
                    }
                    val retryWindowOpen = candidateSurface !== retrySurface ||
                        (setupAttempts < MAX_SETUP_ATTEMPTS &&
                            (nextRetryNanos == 0L || System.nanoTime() >= nextRetryNanos))
                    if (candidateSurface != null &&
                        retryWindowOpen &&
                        targetWidth > 0 &&
                        targetHeight > 0
                    ) {
                        val ok = setupSurface(
                            surface = candidateSurface,
                            width = targetWidth,
                            height = targetHeight,
                            configToml = configForCreate,
                            isOccluded = isOccluded,
                        )
                        if (!ok) {
                            retrySurface = candidateSurface
                            setupAttempts += 1
                            nextRetryNanos = if (setupAttempts < MAX_SETUP_ATTEMPTS) {
                                System.nanoTime() + RETRY_BACKOFF_NANOS
                            } else {
                                0L
                            }
                        } else {
                            retrySurface = candidateSurface
                            nextRetryNanos = 0L
                        }
                        resizeNeeded = false
                        configUpdate = null
                    }
                } else if (attachedSurface != null && attachedSurface?.isValid == false) {
                    val invalidSurface = attachedSurface
                    teardownSurface()
                    retrySurface = invalidSurface
                    setupAttempts += 1
                    nextRetryNanos = if (setupAttempts < MAX_SETUP_ATTEMPTS) {
                        System.nanoTime() + RETRY_BACKOFF_NANOS
                    } else {
                        0L
                    }
                }

                if (nativeHandle != 0L) {
                    if (resizeNeeded) {
                        NativeBridge.nativeResize(nativeHandle, targetWidth, targetHeight)
                    }
                    if (configUpdate != null) {
                        NativeBridge.nativeUpdateConfig(nativeHandle, configUpdate)
                    }
                    NativeBridge.nativeSetOccluded(nativeHandle, isOccluded)
                    if (touchPending) {
                        NativeBridge.nativeOnTouch(nativeHandle, touchX, touchY)
                    }
                }

                val canRender = nativeHandle != 0L &&
                    !isOccluded &&
                    targetWidth > 0 &&
                    targetHeight > 0 &&
                    attachedSurface?.isValid == true

                if (!canRender) {
                    updateLastTargetFps(0)
                    lastFrameNanos = 0L
                    lock.withLock {
                        val pendingRetryWait = !occluded &&
                            pendingSurface != null &&
                            nativeHandle == 0L &&
                            pendingWidth > 0 &&
                            pendingHeight > 0 &&
                            pendingSurface === retrySurface &&
                            setupAttempts < MAX_SETUP_ATTEMPTS &&
                            nextRetryNanos > 0L
                        val surfaceSettled = occluded ||
                            pendingSurface === attachedSurface ||
                            (pendingSurface != null &&
                                pendingSurface === retrySurface &&
                                setupAttempts >= MAX_SETUP_ATTEMPTS) ||
                            pendingWidth <= 0 ||
                            pendingHeight <= 0
                        val renderBlocked = occluded ||
                            nativeHandle == 0L ||
                            pendingWidth <= 0 ||
                            pendingHeight <= 0 ||
                            attachedSurface?.isValid != true
                        if (!shutdown &&
                            detachRequestSeq == detachCompletedSeq &&
                            attachSeq == seenAttachSeq &&
                            !pendingResize &&
                            pendingConfigToml == null &&
                            !hasPendingTouch
                        ) {
                            if (pendingRetryWait && !occluded) {
                                val remaining = nextRetryNanos - System.nanoTime()
                                if (remaining > 0L) {
                                    try {
                                        cond.awaitNanos(remaining)
                                    } catch (_: InterruptedException) {
                                        // Re-check flags on next loop iteration.
                                    }
                                }
                            } else if (surfaceSettled && renderBlocked) {
                                try {
                                    cond.await()
                                } catch (_: InterruptedException) {
                                    // Re-check flags on next loop iteration.
                                }
                            }
                        }
                    }
                    continue
                }

                val frameStartNanos = System.nanoTime()
                val dtSec = if (lastFrameNanos == 0L) {
                    0.0
                } else {
                    ((frameStartNanos - lastFrameNanos) / 1_000_000_000.0).coerceAtLeast(0.0)
                }
                lastFrameNanos = frameStartNanos

                val onBattery = try {
                    onBatteryProvider()
                } catch (_: Exception) {
                    false
                }

                val targetFps = NativeBridge.nativeStepAndRender(nativeHandle, dtSec, onBattery)
                updateLastTargetFps(targetFps)
                if (targetFps >= 30) {
                    touchWokeThisIdle = false
                }

                if (targetFps <= 0) {
                    lastFrameNanos = 0L
                    lock.withLock {
                        if (!shutdown &&
                            detachRequestSeq == detachCompletedSeq &&
                            pendingSurface === attachedSurface &&
                            !pendingResize &&
                            pendingConfigToml == null &&
                            !hasPendingTouch &&
                            !occluded &&
                            lastTargetFps == 0
                        ) {
                            try {
                                cond.await()
                            } catch (_: InterruptedException) {
                                // Re-check flags on next loop iteration.
                            }
                        }
                    }
                    continue
                }

                val swapped = EGL14.eglSwapBuffers(eglDisplay, eglSurface)
                if (!swapped) {
                    val err = EGL14.eglGetError()
                    val brokenSurface = attachedSurface
                    teardownSurface()
                    retrySurface = brokenSurface
                    setupAttempts += 1
                    nextRetryNanos = if (err == EGL14.EGL_CONTEXT_LOST && setupAttempts == 1) {
                        0L
                    } else if (setupAttempts < MAX_SETUP_ATTEMPTS) {
                        System.nanoTime() + RETRY_BACKOFF_NANOS
                    } else {
                        0L
                    }
                    continue
                }
                resetRetryState()

                val currentSurface = attachedSurface
                if (currentSurface != null && currentSurface.isValid && targetFps != lastFrameRateFps) {
                    try {
                        currentSurface.setFrameRate(
                            targetFps.toFloat(),
                            Surface.FRAME_RATE_COMPATIBILITY_DEFAULT,
                            Surface.CHANGE_FRAME_RATE_ONLY_IF_SEAMLESS,
                        )
                        lastFrameRateFps = targetFps
                    } catch (_: IllegalArgumentException) {
                        // Surface may have been invalidated concurrently.
                    } catch (_: IllegalStateException) {
                        // Surface may have been released concurrently.
                    }
                }

                val intervalNanos = 1_000_000_000L / targetFps.toLong()
                val activeWakeIntervalNanos = 1_000_000_000L / (if (onBattery) 30L else 60L)
                var deadlineNanos = frameStartNanos + intervalNanos
                lock.withLock {
                    while (!shutdown &&
                        detachRequestSeq == detachCompletedSeq &&
                        pendingSurface === attachedSurface &&
                        !pendingResize &&
                        pendingConfigToml == null &&
                        !occluded
                    ) {
                        if (targetFps < 30 && hasPendingTouch && !touchWokeThisIdle) {
                            touchWokeThisIdle = true
                            val activeDeadline = frameStartNanos + activeWakeIntervalNanos
                            if (activeDeadline < deadlineNanos) {
                                deadlineNanos = activeDeadline
                            }
                        }
                        val remainingNanos = deadlineNanos - System.nanoTime()
                        if (remainingNanos <= 0L) {
                            break
                        }
                        try {
                            cond.awaitNanos(remainingNanos)
                        } catch (_: InterruptedException) {
                            // Re-check deadline and state flags before continuing.
                        }
                    }
                }
            }
        } finally {
            teardownSurface()
            lock.withLock {
                if (detachRequestSeq > detachCompletedSeq) {
                    detachCompletedSeq = detachRequestSeq
                }
                cond.signalAll()
            }
            EGL14.eglReleaseThread()
        }
    }

    companion object {
        private const val TEARDOWN_TIMEOUT_NANOS = 2_000_000_000L
        private const val MAX_SETUP_ATTEMPTS = 5
        private const val RETRY_BACKOFF_NANOS = 250_000_000L
    }
}
