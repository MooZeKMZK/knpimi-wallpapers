package pl.knpimi.swirl

object NativeBridge {
    init {
        System.loadLibrary("swirl_android")
    }

    @JvmStatic
    external fun nativeCreate(configToml: String): Long

    @JvmStatic
    external fun nativeDestroy(handle: Long)

    @JvmStatic
    external fun nativeUpdateConfig(handle: Long, configToml: String): Boolean

    @JvmStatic
    external fun nativeResize(handle: Long, width: Int, height: Int)

    @JvmStatic
    external fun nativeOnTouch(handle: Long, nx: Float, ny: Float)

    @JvmStatic
    external fun nativeSetOccluded(handle: Long, occluded: Boolean)

    @JvmStatic
    external fun nativeStepAndRender(handle: Long, dtSec: Double, onBattery: Boolean): Int

    @JvmStatic
    external fun nativeDefaultConfigToml(): String
}
