package dev.sidepixel

import android.app.AlertDialog
import android.net.wifi.WifiManager
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.os.Bundle
import android.text.InputType
import android.view.Gravity
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.view.View
import android.view.WindowManager
import android.widget.*
import androidx.activity.ComponentActivity
import androidx.activity.OnBackPressedCallback
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import com.journeyapps.barcodescanner.ScanContract
import com.journeyapps.barcodescanner.ScanOptions
import kotlin.concurrent.thread

class MainActivity : ComponentActivity() {
    private var remote: RemoteControls? = null
    private var current: Session? = null
    private val scanner = registerForActivityResult(ScanContract()) { result ->
        result.contents?.let { connect(it) }
    }
    private val back = object : OnBackPressedCallback(false) {
        override fun handleOnBackPressed() = home()
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        onBackPressedDispatcher.addCallback(this, back)
        home()
    }

    private fun dp(value: Int) = (value * resources.displayMetrics.density).toInt()

    private fun home(message: String = "Scan the code on your desktop to extend your screen.") {
        remote?.close()
        remote = null
        current?.close()
        current = null
        back.isEnabled = false
        window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        WindowCompat.getInsetsController(window, window.decorView).show(WindowInsetsCompat.Type.systemBars())
        val panel = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER
            setBackgroundColor(Color.rgb(13, 19, 27))
        }
        val mint = Color.rgb(123, 239, 197)
        fun label(title: String, size: Float, color: Int) = TextView(this).apply {
            text = title
            textSize = size
            setTextColor(color)
            gravity = Gravity.CENTER
            panel.addView(this)
        }
        label("Sidepixel", 36f, Color.WHITE).setTypeface(Typeface.DEFAULT, Typeface.BOLD)
        label(message, 16f, Color.LTGRAY).setPadding(dp(20), dp(8), dp(20), dp(24))
        label("Scan QR code", 17f, Color.BLACK).apply {
            background = GradientDrawable().apply { cornerRadius = dp(14).toFloat(); setColor(mint) }
            setPadding(dp(38), dp(14), dp(38), dp(14))
            setOnClickListener {
                scanner.launch(ScanOptions().setDesiredBarcodeFormats(ScanOptions.QR_CODE)
                    .setPrompt("Scan the Sidepixel code").setBeepEnabled(false))
            }
        }
        label("Enter pairing text", 14f, mint).apply {
            setPadding(dp(14), dp(14), dp(14), dp(14))
            setOnClickListener {
                val input = EditText(this@MainActivity).apply {
                    inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_PASSWORD
                    hint = "SP4 …"
                    imeOptions = android.view.inputmethod.EditorInfo.IME_ACTION_DONE or
                        android.view.inputmethod.EditorInfo.IME_FLAG_NO_EXTRACT_UI
                }
                val pairing = AlertDialog.Builder(this@MainActivity).setTitle("Desktop pairing text")
                    .setView(input).setNegativeButton("Cancel", null)
                    .setPositiveButton("Connect") { _, _ -> connect(input.text.toString().trim()) }.show()
                input.setOnEditorActionListener { _, _, _ ->
                    pairing.getButton(AlertDialog.BUTTON_POSITIVE).performClick()
                }
            }
        }
        setContentView(panel)
    }

    private fun connect(code: String) {
        val session = runCatching { Session(code) }.getOrElse {
            home("Invalid code. Scan the one shown by Sidepixel.")
            return
        }
        current = session
        back.isEnabled = true
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        WindowCompat.getInsetsController(window, window.decorView).hide(WindowInsetsCompat.Type.systemBars())
        val root = FrameLayout(this).apply { setBackgroundColor(Color.BLACK) }
        val screen = SurfaceView(this)
        root.addView(screen, FrameLayout.LayoutParams(-1, -1, Gravity.CENTER))
        root.addOnLayoutChangeListener { _, _, _, _, _, _, _, _, _ ->
            val width = minOf(root.width, root.height * 16 / 9)
            if (screen.layoutParams.width != width) {
                screen.layoutParams = FrameLayout.LayoutParams(width, width * 9 / 16, Gravity.CENTER)
            }
        }
        val progress = ProgressBar(this)
        root.addView(progress, FrameLayout.LayoutParams(dp(48), dp(48), Gravity.CENTER))
        val controls = RemoteControls(this, root, screen, session::send)
        remote = controls
        screen.holder.addCallback(object : SurfaceHolder.Callback {
            override fun surfaceCreated(holder: SurfaceHolder) {
                thread(name = "sidepixel-video") {
                    var enabled = false
                    var lostAt = 0L
                    val wifi = acquireStreamingWifi()
                    try {
                        while (!session.closed && holder.surface.isValid) {
                            var first = true
                            try {
                                AvcPlayer(holder.surface).use { player ->
                                    session.receive {
                                        player.play(it)
                                        if (first) {
                                            first = false
                                            lostAt = 0L
                                            runOnUiThread {
                                                if (current === session) {
                                                    progress.visibility = View.GONE
                                                    if (!enabled && session.interactive) {
                                                        controls.enable()
                                                        enabled = true
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            } catch (e: java.io.IOException) {
                                if (session.closed) break
                                val now = android.os.SystemClock.elapsedRealtime()
                                if (lostAt == 0L) lostAt = now
                                if (!session.resumable || e is javax.net.ssl.SSLHandshakeException ||
                                    now - lostAt >= 20_000) throw e
                                runOnUiThread {
                                    if (current === session) {
                                        controls.close()
                                        progress.visibility = View.VISIBLE
                                    }
                                }
                                Thread.sleep(650)
                            }
                        }
                    } catch (e: Exception) {
                        runOnUiThread {
                            if (current === session) home("Stream ended. Start a new stream and scan again.")
                        }
                    } finally {
                        runCatching { wifi?.release() }
                        session.close()
                    }
                }
            }
            override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) = Unit
            override fun surfaceDestroyed(holder: SurfaceHolder) = session.close()
        })
        setContentView(root)
    }

    private fun acquireStreamingWifi(): WifiManager.WifiLock? {
        if (android.os.Build.VERSION.SDK_INT < 29) return null
        return runCatching {
            applicationContext.getSystemService(WifiManager::class.java)
                ?.createWifiLock(WifiManager.WIFI_MODE_FULL_LOW_LATENCY, "Sidepixel:stream")
                ?.apply { acquire() }
        }.getOrNull()
    }

    override fun onStop() {
        if (current != null) home()
        super.onStop()
    }
}
