package io.github.theonlyrealagentp.tabraw;

import android.view.KeyEvent;

/** Android keys as Linux key codes on a US keyboard, which is what the program is told it has. */
final class Keys {
    private static final int[] CODES = new int[320];
    private static final char[] PLAIN = new char[128], SHIFTED = new char[128];
    static final int ESC = 1, BACKSPACE = 14, TAB = 15, ENTER = 28, CTRL = 29, SHIFT = 42, ALT = 56, DELETE = 111;

    private static void row(int code, String plain, String shifted, int... keys) {
        for (int i = 0; i < plain.length(); i++) {
            PLAIN[code + i] = plain.charAt(i);
            SHIFTED[code + i] = shifted.charAt(i);
            if (i < keys.length) CODES[keys[i]] = code + i;
        }
    }

    private static void letters(int code, String s) {
        for (int i = 0; i < s.length(); i++) CODES[KeyEvent.KEYCODE_A + s.charAt(i) - 'a'] = code + i;
    }

    static {
        row(2, "1234567890-=", "!@#$%^&*()_+", 8, 9, 10, 11, 12, 13, 14, 15, 16, 7, KeyEvent.KEYCODE_MINUS, KeyEvent.KEYCODE_EQUALS);
        row(16, "qwertyuiop[]", "QWERTYUIOP{}");
        row(30, "asdfghjkl;'`", "ASDFGHJKL:\"~");
        row(43, "\\zxcvbnm,./", "|ZXCVBNM<>?");
        row(57, " ", " ", KeyEvent.KEYCODE_SPACE);
        letters(16, "qwertyuiop");
        letters(30, "asdfghjkl");
        letters(44, "zxcvbnm");
        int[][] more = {
            {KeyEvent.KEYCODE_LEFT_BRACKET, 26}, {KeyEvent.KEYCODE_RIGHT_BRACKET, 27}, {KeyEvent.KEYCODE_SEMICOLON, 39},
            {KeyEvent.KEYCODE_APOSTROPHE, 40}, {KeyEvent.KEYCODE_GRAVE, 41}, {KeyEvent.KEYCODE_BACKSLASH, 43},
            {KeyEvent.KEYCODE_COMMA, 51}, {KeyEvent.KEYCODE_PERIOD, 52}, {KeyEvent.KEYCODE_SLASH, 53},
            {KeyEvent.KEYCODE_BACK, ESC}, {KeyEvent.KEYCODE_ESCAPE, ESC}, {KeyEvent.KEYCODE_DEL, BACKSPACE}, {KeyEvent.KEYCODE_FORWARD_DEL, DELETE},
            {KeyEvent.KEYCODE_TAB, TAB}, {KeyEvent.KEYCODE_ENTER, ENTER}, {KeyEvent.KEYCODE_NUMPAD_ENTER, 96},
            {KeyEvent.KEYCODE_CTRL_LEFT, CTRL}, {KeyEvent.KEYCODE_CTRL_RIGHT, 97}, {KeyEvent.KEYCODE_SHIFT_LEFT, SHIFT}, {KeyEvent.KEYCODE_SHIFT_RIGHT, 54},
            {KeyEvent.KEYCODE_ALT_LEFT, ALT}, {KeyEvent.KEYCODE_ALT_RIGHT, 100}, {KeyEvent.KEYCODE_CAPS_LOCK, 58},
            {KeyEvent.KEYCODE_DPAD_UP, 103}, {KeyEvent.KEYCODE_DPAD_DOWN, 108}, {KeyEvent.KEYCODE_DPAD_LEFT, 105}, {KeyEvent.KEYCODE_DPAD_RIGHT, 106},
            {KeyEvent.KEYCODE_PAGE_UP, 104}, {KeyEvent.KEYCODE_PAGE_DOWN, 109}, {KeyEvent.KEYCODE_MOVE_HOME, 102}, {KeyEvent.KEYCODE_MOVE_END, 107},
            {KeyEvent.KEYCODE_INSERT, 110}, {KeyEvent.KEYCODE_F11, 87}, {KeyEvent.KEYCODE_F12, 88},
        };
        for (int[] m : more) CODES[m[0]] = m[1];
        for (int i = 0; i < 10; i++) CODES[KeyEvent.KEYCODE_F1 + i] = 59 + i;
    }

    /** 0 for keys that are left to the system. */
    static int code(KeyEvent e) {
        int key = e.getKeyCode();
        switch (key) {
            case KeyEvent.KEYCODE_VOLUME_UP: case KeyEvent.KEYCODE_VOLUME_DOWN: case KeyEvent.KEYCODE_VOLUME_MUTE:
            case KeyEvent.KEYCODE_POWER: case KeyEvent.KEYCODE_HOME: case KeyEvent.KEYCODE_META_LEFT: case KeyEvent.KEYCODE_META_RIGHT:
                return 0;
        }
        // By letter first: Ctrl+Z is where Z is printed, whatever the layout.
        int code = key > 0 && key < CODES.length ? CODES[key] : 0;
        return code != 0 ? code : e.getScanCode();
    }

    /** What the program would type for this key, or 0. */
    static char types(int code, boolean shift, boolean caps) {
        if (code <= 0 || code >= PLAIN.length) return 0;
        char c = PLAIN[code];
        return shift != (caps && Character.isLetter(c)) ? SHIFTED[code] : c;
    }

    private Keys() {}
}
