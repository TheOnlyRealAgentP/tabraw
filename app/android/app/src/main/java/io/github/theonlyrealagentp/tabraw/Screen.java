package io.github.theonlyrealagentp.tabraw;

import android.content.Context;
import android.graphics.Bitmap;
import android.text.InputType;
import android.view.InputDevice;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.PointerIcon;
import android.view.SurfaceHolder;
import android.view.SurfaceView;
import android.view.inputmethod.BaseInputConnection;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;
import android.view.inputmethod.InputMethodManager;

import java.util.HashSet;
import java.util.Set;

/** Shows the program and passes on fingers, pen, mouse, trackpad and keys. */
@SuppressWarnings("ViewConstructor")
final class Screen extends SurfaceView implements SurfaceHolder.Callback {
    interface Owner {
        void sized(int width, int height);
    }

    private final Owner owner;
    private final Set<Integer> held = new HashSet<>();
    private int buttons;
    private boolean penNear, digits, typing, swiping, pinching;
    private float swipeX, swipeY;

    Screen(Context context, Owner owner) {
        super(context);
        this.owner = owner;
        getHolder().addCallback(this);
        setFocusable(true);
        setFocusableInTouchMode(true);
        setDefaultFocusHighlightEnabled(false);
        // Pen, finger and mouse events as they happen, not once per frame.
        requestUnbufferedDispatch(InputDevice.SOURCE_CLASS_POINTER);
    }

    @Override
    public void surfaceCreated(SurfaceHolder holder) {}

    @Override
    public void surfaceChanged(SurfaceHolder holder, int format, int width, int height) {
        owner.sized(width, height);
        Native.setSurface(holder.getSurface());
    }

    @Override
    public void surfaceDestroyed(SurfaceHolder holder) {
        Native.setSurface(null);
    }

    // Fingers, pen and mouse

    @Override
    public boolean onTouchEvent(MotionEvent e) {
        if (e.getActionMasked() == MotionEvent.ACTION_DOWN) {
            requestFocus();
            requestUnbufferedDispatch(e);
        }
        if (e.isFromSource(InputDevice.SOURCE_MOUSE)) return mouse(e);
        int index = e.getActionIndex(), tool = e.getToolType(index);
        if (tool == MotionEvent.TOOL_TYPE_STYLUS || tool == MotionEvent.TOOL_TYPE_ERASER) return pen(e, index);
        fingers(e);
        return true;
    }

    private void fingers(MotionEvent e) {
        long time = e.getEventTime();
        int index = e.getActionIndex(), id = e.getPointerId(index);
        switch (e.getActionMasked()) {
            case MotionEvent.ACTION_DOWN:
            case MotionEvent.ACTION_POINTER_DOWN:
                Native.touch(Native.DOWN, id, e.getX(index), e.getY(index), time);
                break;
            case MotionEvent.ACTION_MOVE:
                for (int i = 0; i < e.getPointerCount(); i++) {
                    if (e.getToolType(i) != MotionEvent.TOOL_TYPE_STYLUS) Native.touch(Native.MOVE, e.getPointerId(i), e.getX(i), e.getY(i), time);
                }
                break;
            case MotionEvent.ACTION_UP:
            case MotionEvent.ACTION_POINTER_UP:
                // A palm that Android noticed too late is taken back, not lifted.
                if ((e.getFlags() & MotionEvent.FLAG_CANCELED) != 0) {
                    Native.touch(Native.CANCEL, 0, 0, 0, time);
                    return;
                }
                Native.touch(Native.UP, id, 0, 0, time);
                break;
            case MotionEvent.ACTION_CANCEL:
                Native.touch(Native.CANCEL, 0, 0, 0, time);
                return;
            default:
                return;
        }
        Native.touch(Native.FRAME, 0, 0, 0, time);
    }

    private boolean pen(MotionEvent e, int i) {
        int action = e.getActionMasked();
        long time = e.getEventTime();
        if (action == MotionEvent.ACTION_HOVER_EXIT) {
            // Also comes right before the tip touches; the next event tells which it was.
            postDelayed(penGone, 60);
            return true;
        }
        removeCallbacks(penGone);
        penNear = true;
        boolean down = action == MotionEvent.ACTION_DOWN || action == MotionEvent.ACTION_POINTER_DOWN || action == MotionEvent.ACTION_MOVE;
        int flags = (down ? 1 : 0)
            | ((e.getButtonState() & (MotionEvent.BUTTON_STYLUS_PRIMARY | MotionEvent.BUTTON_SECONDARY)) != 0 ? 2 : 0)
            | (e.getToolType(i) == MotionEvent.TOOL_TYPE_ERASER ? 4 : 0);
        for (int h = 0; h < e.getHistorySize(); h++) {
            Native.pen(e.getHistoricalX(i, h), e.getHistoricalY(i, h), e.getHistoricalPressure(i, h),
                e.getHistoricalAxisValue(MotionEvent.AXIS_TILT, i, h), e.getHistoricalOrientation(i, h), flags, e.getHistoricalEventTime(h));
        }
        Native.pen(e.getX(i), e.getY(i), down ? e.getPressure(i) : 0, e.getAxisValue(MotionEvent.AXIS_TILT, i), e.getOrientation(i), flags, time);
        if (action == MotionEvent.ACTION_CANCEL) penGone.run();
        return true;
    }

    private final Runnable penGone = () -> {
        if (penNear) Native.penOut(android.os.SystemClock.uptimeMillis());
        penNear = false;
    };

    private boolean mouse(MotionEvent e) {
        long time = e.getEventTime();
        float x = e.getX(), y = e.getY();
        int action = e.getActionMasked();
        if (trackpad(e, action, time)) return true;
        if (action == MotionEvent.ACTION_HOVER_EXIT) {
            if (e.getButtonState() == 0 && (x < 0 || y < 0 || x >= getWidth() || y >= getHeight())) Native.pointerLeave();
            return true;
        }
        for (int h = 0; h < e.getHistorySize(); h++) Native.pointerMove(e.getHistoricalX(h), e.getHistoricalY(h), e.getHistoricalEventTime(h));
        Native.pointerMove(x, y, time);
        int now = e.getButtonState();
        if (action == MotionEvent.ACTION_UP || action == MotionEvent.ACTION_CANCEL) now = 0;
        // Some mice and touchpads press without saying which button.
        else if (action == MotionEvent.ACTION_DOWN && now == 0) now = MotionEvent.BUTTON_PRIMARY;
        else if (action == MotionEvent.ACTION_MOVE && now == 0) now = buttons;
        setButtons(now, time);
        return true;
    }

    private void setButtons(int now, long time) {
        int[][] map = {{MotionEvent.BUTTON_PRIMARY, 0x110}, {MotionEvent.BUTTON_SECONDARY, 0x111}, {MotionEvent.BUTTON_TERTIARY, 0x112},
            {MotionEvent.BUTTON_BACK, 0x113}, {MotionEvent.BUTTON_FORWARD, 0x114}};
        for (int[] m : map) {
            if (((now ^ buttons) & m[0]) != 0) Native.pointerButton(m[1], (now & m[0]) != 0, time);
        }
        buttons = now;
    }

    /** Two fingers on the trackpad of a keyboard cover: Android sends them as a drag of the pointer. */
    private boolean trackpad(MotionEvent e, int action, long time) {
        int kind = e.getClassification();
        boolean swipe = kind == MotionEvent.CLASSIFICATION_TWO_FINGER_SWIPE, zoom = kind == MotionEvent.CLASSIFICATION_PINCH;
        if (!swipe && !zoom && !swiping) return false;
        if (action == MotionEvent.ACTION_DOWN) {
            swiping = true;
            pinching = zoom;
            swipeX = e.getX();
            swipeY = e.getY();
            Native.pointerMove(swipeX, swipeY, time);
            if (zoom) Native.padPinch(Native.DOWN, 1, time);
            else Native.padScroll(Native.DOWN, 0, 0, time);
        } else if (action == MotionEvent.ACTION_MOVE && !pinching) {
            Native.padScroll(Native.MOVE, e.getX() - swipeX, e.getY() - swipeY, time);
            swipeX = e.getX();
            swipeY = e.getY();
        } else if (action == MotionEvent.ACTION_MOVE && android.os.Build.VERSION.SDK_INT >= 34) {
            float scale = e.getAxisValue(MotionEvent.AXIS_GESTURE_PINCH_SCALE_FACTOR);
            for (int h = 0; h < e.getHistorySize(); h++) scale *= e.getHistoricalAxisValue(MotionEvent.AXIS_GESTURE_PINCH_SCALE_FACTOR, h);
            if (scale > 0) Native.padPinch(Native.MOVE, scale, time);
        } else if (action == MotionEvent.ACTION_UP || action == MotionEvent.ACTION_CANCEL) {
            if (pinching) Native.padPinch(Native.UP, 1, time);
            else Native.padScroll(Native.UP, 0, 0, time);
            swiping = false;
        }
        return true;
    }

    @Override
    public boolean onGenericMotionEvent(MotionEvent e) {
        int action = e.getActionMasked();
        if (action == MotionEvent.ACTION_SCROLL) {
            Native.pointerMove(e.getX(), e.getY(), e.getEventTime());
            Native.pointerScroll(e.getAxisValue(MotionEvent.AXIS_HSCROLL), -e.getAxisValue(MotionEvent.AXIS_VSCROLL), e.getEventTime());
            return true;
        }
        if (action == MotionEvent.ACTION_BUTTON_PRESS || action == MotionEvent.ACTION_BUTTON_RELEASE) {
            if (e.isFromSource(InputDevice.SOURCE_MOUSE) && !swiping) setButtons(e.getButtonState(), e.getEventTime());
            return true;
        }
        return super.onGenericMotionEvent(e);
    }

    @Override
    public boolean onHoverEvent(MotionEvent e) {
        int tool = e.getToolType(0);
        if (tool == MotionEvent.TOOL_TYPE_STYLUS || tool == MotionEvent.TOOL_TYPE_ERASER) return pen(e, 0);
        return e.isFromSource(InputDevice.SOURCE_MOUSE) ? mouse(e) : super.onHoverEvent(e);
    }

    void setCursor(int[] pixels, int kind, int width, int height, int x, int y) {
        PointerIcon icon = PointerIcon.getSystemIcon(getContext(), kind == 0 ? PointerIcon.TYPE_NULL : PointerIcon.TYPE_ARROW);
        if (kind == 2 && width > 0 && height > 0) {
            Bitmap picture = Bitmap.createBitmap(pixels, width, height, Bitmap.Config.ARGB_8888);
            icon = PointerIcon.create(picture, Math.max(0, Math.min(x, width - 1)), Math.max(0, Math.min(y, height - 1)));
        }
        setPointerIcon(icon);
    }

    // Keys and text

    @Override
    public boolean onKeyDown(int key, KeyEvent e) {
        int code = Keys.code(e);
        if (code == 0) return super.onKeyDown(key, e);
        int typed = e.getUnicodeChar();
        boolean shortcut = e.isCtrlPressed() || (e.getMetaState() & KeyEvent.META_ALT_LEFT_ON) != 0;
        boolean dead = (typed & android.view.KeyCharacterMap.COMBINING_ACCENT) != 0;
        if (!shortcut && !dead && typed > ' ' && typed != Keys.types(code, e.isShiftPressed(), e.isCapsLockOn())) {
            // Another layout than the US one, so send what is printed on the key.
            Native.text(Native.TYPED, new String(Character.toChars(typed)));
            return true;
        }
        // The program repeats held keys itself.
        if (e.getRepeatCount() == 0 && held.add(code)) Native.key(code, true, e.getEventTime());
        return true;
    }

    @Override
    public boolean onKeyUp(int key, KeyEvent e) {
        int code = Keys.code(e);
        if (code == 0) return super.onKeyUp(key, e);
        if (held.remove(code)) Native.key(code, false, e.getEventTime());
        return true;
    }

    /** Android doesn't report keys that are let go in another window. */
    void releaseKeys() {
        long time = android.os.SystemClock.uptimeMillis();
        for (int code : held) Native.key(code, false, time);
        held.clear();
        setButtons(0, time);
    }

    static void press(int code) {
        long time = android.os.SystemClock.uptimeMillis();
        Native.key(code, true, time);
        Native.key(code, false, time);
    }

    void keyboard(boolean show, boolean digits) {
        InputMethodManager manager = getContext().getSystemService(InputMethodManager.class);
        boolean restart = show && digits != this.digits;
        this.digits = digits;
        typing = show;
        if (show) {
            requestFocus();
            if (restart) manager.restartInput(this);
            manager.showSoftInput(this, 0);
        } else {
            manager.hideSoftInputFromWindow(getWindowToken(), 0);
        }
    }

    boolean isTyping() {
        return typing;
    }

    @Override
    public boolean onCheckIsTextEditor() {
        return typing;
    }

    @Override
    public InputConnection onCreateInputConnection(EditorInfo info) {
        info.inputType = digits ? InputType.TYPE_CLASS_NUMBER | InputType.TYPE_NUMBER_FLAG_DECIMAL | InputType.TYPE_NUMBER_FLAG_SIGNED
            : InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS;
        info.imeOptions = EditorInfo.IME_FLAG_NO_FULLSCREEN | EditorInfo.IME_FLAG_NO_EXTRACT_UI | EditorInfo.IME_ACTION_DONE;
        return new BaseInputConnection(this, false) {
            private String composing = "";

            @Override
            public boolean commitText(CharSequence text, int cursor) {
                composing = "";
                if (text.toString().equals("\n")) press(Keys.ENTER);
                else Native.text(Native.TYPED, text.toString());
                return true;
            }

            @Override
            public boolean setComposingText(CharSequence text, int cursor) {
                composing = text.toString();
                Native.text(Native.COMPOSING, composing);
                return true;
            }

            @Override
            public boolean finishComposingText() {
                if (!composing.isEmpty()) Native.text(Native.TYPED, composing);
                composing = "";
                return true;
            }

            @Override
            public boolean deleteSurroundingText(int before, int after) {
                for (int i = 0; i < Math.min(before, 100); i++) press(Keys.BACKSPACE);
                for (int i = 0; i < Math.min(after, 100); i++) press(Keys.DELETE);
                return true;
            }

            @Override
            public boolean performEditorAction(int action) {
                press(Keys.ENTER);
                return true;
            }
        };
    }
}
