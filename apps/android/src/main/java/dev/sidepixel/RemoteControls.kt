package dev.sidepixel

import android.annotation.SuppressLint
import android.app.Activity
import android.app.AlertDialog
import android.graphics.Color
import android.text.InputType
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.view.ViewConfiguration
import android.view.WindowManager
import android.widget.*
import java.nio.ByteBuffer
import kotlin.math.abs
import kotlin.math.roundToInt

internal object Packet {
    fun point(x: Float, y: Float) = pair(1, coordinate(x), coordinate(y))
    private fun coordinate(value: Float) = (value.coerceIn(0f, 1f) * 65535).roundToInt()
    fun move(x: Int, y: Int) = pair(2, x, y)
    private fun pair(type: Int, x: Int, y: Int) = ByteBuffer.allocate(5)
        .put(type.toByte()).putShort(x.toShort()).putShort(y.toShort()).array()
    fun scroll(dy: Int) = ByteBuffer.allocate(3).put(6).putShort(dy.toShort()).array()
    fun key(index: Int) = byteArrayOf(8, index.toByte())
    fun text(value: String) = byteArrayOf(7) + value.toByteArray()
}

internal class RemoteControls(
    private val activity: Activity,
    private val root: FrameLayout,
    private val video: View,
    private val send: (ByteArray) -> Unit
) {
    private var trackpad = false
    private var held = false
    private var moved = false
    private var multi = false
    private var startX = 0f
    private var startY = 0f
    private var lastX = 0f
    private var lastY = 0f
    private var scrollY = 0f
    private val slop = ViewConfiguration.get(activity).scaledTouchSlop
    private val density = activity.resources.displayMetrics.density
    private val hold = Runnable {
        if (!multi && !moved) {
            held = true
            send(byteArrayOf(3))
            video.performHapticFeedback(android.view.HapticFeedbackConstants.LONG_PRESS)
        }
    }

    @SuppressLint("ClickableViewAccessibility")
    fun enable() {
        video.setOnTouchListener { _, event -> touch(event) }
        val bar = LinearLayout(activity).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(0xaa101924.toInt())
        }
        fun action(title: String, run: (TextView) -> Unit) {
            val button = TextView(activity).apply {
                text = title
                textSize = 13f
                gravity = Gravity.CENTER
                setTextColor(Color.rgb(123, 239, 197))
                setOnClickListener { run(this) }
            }
            bar.addView(button, (74 * density).toInt(), (48 * density).toInt())
        }
        action("Touch") {
            trackpad = !trackpad
            it.text = if (trackpad) "Pad" else "Touch"
        }
        action("Keys") { keyboard() }
        action("Right") { send(byteArrayOf(5)) }
        root.addView(bar, FrameLayout.LayoutParams(-2, -2, Gravity.END or Gravity.CENTER_VERTICAL))
    }

    private fun release() {
        video.removeCallbacks(hold)
        if (held) send(byteArrayOf(4))
        held = false
    }

    private fun touch(e: MotionEvent): Boolean {
        val x = e.x
        val y = e.y
        when (e.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                moved = false
                multi = false
                startX = x
                startY = y
                lastX = x
                lastY = y
                if (!trackpad) send(Packet.point(x / video.width, y / video.height))
                video.postDelayed(hold, ViewConfiguration.getLongPressTimeout().toLong())
            }
            MotionEvent.ACTION_POINTER_DOWN -> {
                release()
                multi = true
                scrollY = (e.getY(0) + e.getY(1)) / 2
            }
            MotionEvent.ACTION_MOVE -> {
                if (multi) {
                    if (e.pointerCount >= 2) {
                        val center = (e.getY(0) + e.getY(1)) / 2
                        val delta = ((scrollY - center) / density).roundToInt()
                        if (abs(delta) >= 2) {
                            send(Packet.scroll(delta))
                            scrollY = center
                        }
                    }
                } else {
                    if (abs(x - startX) > slop || abs(y - startY) > slop) {
                        moved = true
                        video.removeCallbacks(hold)
                    }
                    if (moved || held) {
                        if (trackpad) {
                            send(Packet.move((x - lastX).roundToInt(), (y - lastY).roundToInt()))
                        } else {
                            send(Packet.point(x / video.width, y / video.height))
                        }
                        lastX = x
                        lastY = y
                    }
                }
            }
            MotionEvent.ACTION_UP -> {
                if (!multi && !held && !moved) {
                    send(byteArrayOf(3))
                    held = true
                }
                release()
            }
            MotionEvent.ACTION_CANCEL -> release()
        }
        return true
    }

    private var keyboardDialog: AlertDialog? = null

    fun close() {
        release()
        keyboardDialog?.dismiss()
        keyboardDialog = null
    }

    private fun keyboard() {
        val panel = LinearLayout(activity).apply { orientation = LinearLayout.VERTICAL }
        val text = EditText(activity).apply {
            hint = "Type or paste text"
            imeOptions = android.view.inputmethod.EditorInfo.IME_ACTION_SEND or
                android.view.inputmethod.EditorInfo.IME_FLAG_NO_EXTRACT_UI
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
            filters = arrayOf(android.text.InputFilter.LengthFilter(1024))
            setOnEditorActionListener { _, _, _ ->
                if (length() > 0) send(Packet.text(this.text.toString()))
                this.text.clear()
                true
            }
        }
        panel.addView(text)
        val row = LinearLayout(activity)
        listOf("Enter", "⌫", "Tab", "Esc", "←", "→", "↑", "↓").forEachIndexed { index, label ->
            row.addView(Button(activity).apply {
                this.text = label
                isAllCaps = false
                setPadding(0, 0, 0, 0)
                setOnClickListener {
                    if (text.length() > 0) {
                        send(Packet.text(text.text.toString()))
                        text.text.clear()
                    }
                    send(Packet.key(index))
                }
            }, LinearLayout.LayoutParams(0, -2, 1f))
        }
        panel.addView(row)
        val dialog = AlertDialog.Builder(activity).setView(panel)
            .setNegativeButton("Close", null)
            .setPositiveButton("Send") { _, _ ->
                if (text.length() > 0) send(Packet.text(text.text.toString()))
            }.create()
        keyboardDialog = dialog
        dialog.setOnDismissListener { keyboardDialog = null }
        text.requestFocus()
        dialog.window?.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_VISIBLE)
        dialog.show()
    }
}
