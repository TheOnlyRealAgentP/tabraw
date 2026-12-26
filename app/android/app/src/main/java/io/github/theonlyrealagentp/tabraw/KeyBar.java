package io.github.theonlyrealagentp.tabraw;

import android.content.Context;
import android.content.SharedPreferences;
import android.content.res.Configuration;
import android.graphics.drawable.GradientDrawable;
import android.os.SystemClock;
import android.view.Gravity;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewConfiguration;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.TextView;

/** A small handle that opens to the keys a tablet lacks. It can be dragged anywhere. Not shown while a keyboard is attached. */
final class KeyBar extends LinearLayout {
    private final Screen screen;
    private final LinearLayout keys;
    private final float dp;
    private final SharedPreferences saved;
    private int raised;

    KeyBar(Context context, Screen screen) {
        super(context);
        this.screen = screen;
        dp = getResources().getDisplayMetrics().density;
        saved = context.getSharedPreferences("keys", Context.MODE_PRIVATE);
        setGravity(Gravity.CENTER_VERTICAL);
        GradientDrawable back = new GradientDrawable();
        back.setColor(0xb0303030);
        back.setCornerRadius(20 * dp);
        setBackground(back);
        keys = new LinearLayout(context);
        keys.setVisibility(GONE);
        TextView handle = button("\u2026", R.string.keys);
        handle.setOnClickListener(v -> toggle());
        handle.setOnTouchListener(new Drag());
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
        p.setMargins(Math.round(6 * dp), 0, 0, Math.round(54 * dp));   // above the last row of the left panel
        return p;
    }

    void raise(int height) {
        raised = height;
        settle();
    }

    /** Where it was dragged to, kept on the screen when that got smaller, and above the keyboard. */
    private void settle() {
        View parent = (View) getParent();
        if (parent == null || parent.getHeight() == 0) return;
        float x = saved.getFloat("x", 0) * dp, y = saved.getFloat("y", 0) * dp;
        setTranslationX(Math.max(-getLeft(), Math.min(x, parent.getWidth() - getRight())));
        setTranslationY(Math.max(-getTop(), Math.min(y, parent.getHeight() - raised - getBottom())));
    }

    @Override
    protected void onLayout(boolean changed, int l, int t, int r, int b) {
        super.onLayout(changed, l, t, r, b);
        settle();
    }

    private final class Drag implements OnTouchListener {
        private final int slop = ViewConfiguration.get(getContext()).getScaledTouchSlop();
        private float downX, downY, fromX, fromY;
        private boolean moving;

        @Override
        public boolean onTouch(View v, MotionEvent e) {
            switch (e.getActionMasked()) {
                case MotionEvent.ACTION_DOWN:
                    downX = e.getRawX();
                    downY = e.getRawY();
                    fromX = getTranslationX();
                    fromY = getTranslationY();
                    moving = false;
                    return true;
                case MotionEvent.ACTION_MOVE:
                    float x = e.getRawX() - downX, y = e.getRawY() - downY;
                    if (!moving && Math.hypot(x, y) < slop) return true;
                    moving = true;
                    saved.edit().putFloat("x", (fromX + x) / dp).putFloat("y", (fromY + y) / dp).apply();
                    settle();
                    return true;
                case MotionEvent.ACTION_UP:
                    if (!moving) v.performClick();
                    else saved.edit().putFloat("x", getTranslationX() / dp).putFloat("y", getTranslationY() / dp).apply();
                    return true;
                default:
                    return true;
            }
        }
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
