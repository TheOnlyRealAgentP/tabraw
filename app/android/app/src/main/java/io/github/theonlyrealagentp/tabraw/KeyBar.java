package io.github.theonlyrealagentp.tabraw;

import android.content.Context;
import android.content.res.Configuration;
import android.graphics.drawable.GradientDrawable;
import android.os.SystemClock;
import android.view.Gravity;
import android.view.MotionEvent;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.TextView;

/** A small handle at the bottom edge that opens to the keys a tablet lacks. Not shown while a keyboard is attached. */
final class KeyBar extends LinearLayout {
    private final Screen screen;
    private final LinearLayout keys;
    private final float dp;

    KeyBar(Context context, Screen screen) {
        super(context);
        this.screen = screen;
        dp = getResources().getDisplayMetrics().density;
        setGravity(Gravity.CENTER_VERTICAL);
        GradientDrawable back = new GradientDrawable();
        back.setColor(0xb0303030);
        back.setCornerRadius(20 * dp);
        setBackground(back);
        keys = new LinearLayout(context);
        keys.setVisibility(GONE);
        TextView handle = button("\u2026", R.string.keys);
        handle.setOnClickListener(v -> toggle());
        addView(handle);
        addView(keys);
        TextView board = button("\u2328", R.string.keyboard);
        board.setOnClickListener(v -> screen.keyboard(!screen.isTyping(), false));
        keys.addView(board);
        action("Esc", Keys.ESC);
        modifier("Ctrl", Keys.CTRL);
        modifier("Shift", Keys.SHIFT);
        modifier("Alt", Keys.ALT);
        action("Tab", Keys.TAB);
        update();
    }

    FrameLayout.LayoutParams place() {
        FrameLayout.LayoutParams p = new FrameLayout.LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT, Gravity.BOTTOM | Gravity.START);
        p.setMargins(Math.round(6 * dp), 0, 0, Math.round(6 * dp));
        return p;
    }

    void raise(int height) {
        setTranslationY(-height);
    }

    void update() {
        Configuration c = getResources().getConfiguration();
        boolean attached = c.keyboard == Configuration.KEYBOARD_QWERTY && c.hardKeyboardHidden != Configuration.HARDKEYBOARDHIDDEN_YES;
        setVisibility(attached ? GONE : VISIBLE);
        if (attached) letGo();
    }

    private void toggle() {
        boolean open = keys.getVisibility() != VISIBLE;
        keys.setVisibility(open ? VISIBLE : GONE);
        if (!open) letGo();
    }

    private void letGo() {
        for (int i = 0; i < keys.getChildCount(); i++) {
            if (keys.getChildAt(i).isActivated()) keys.getChildAt(i).performClick();
        }
    }

    private TextView button(String text, int description) {
        TextView v = new TextView(getContext());
        v.setText(text);
        if (description != 0) v.setContentDescription(getContext().getString(description));
        v.setTextColor(0xffe8e8e8);
        v.setTextSize(15);
        v.setGravity(Gravity.CENTER);
        v.setMinWidth(Math.round(44 * dp));
        v.setMinHeight(Math.round(40 * dp));
        return v;
    }

    private void action(String text, int code) {
        TextView v = button(text, 0);
        v.setOnClickListener(x -> Screen.press(code));
        keys.addView(v);
    }

    /** Stays down until tapped again, so that the other hand is free for the picture. */
    private void modifier(String text, int code) {
        TextView v = button(text, 0);
        v.setOnClickListener(x -> {
            v.setActivated(!v.isActivated());
            v.setTextColor(v.isActivated() ? 0xffffb347 : 0xffe8e8e8);
            Native.key(code, v.isActivated(), SystemClock.uptimeMillis());
        });
        keys.addView(v);
    }

    @Override
    public boolean onTouchEvent(MotionEvent e) {
        return true;
    }
}
