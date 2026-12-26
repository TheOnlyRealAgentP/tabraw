package io.github.theonlyrealagentp.tabraw;

import android.view.Surface;

/** The display server and the program it shows, both in libtabraw.so (port/app/rust). */
final class Native {
    static {
        System.loadLibrary("tabraw");
    }

    /** What the program asks for. Called on the server's thread. */
    interface Listener {
        void keyboard(boolean show, boolean digits);
        void clipboard(String text);
        void cursor(int[] pixels, int kind, int width, int height, int x, int y);
        void openUri(String uri);
        void share(String[] paths);
        void saved(String path);
        void busy(boolean busy);
        void pick();
    }

    static volatile Listener listener;

    /** Not Os.setenv: on emulators that translate ARM code, Java has an environment of its own. */
    static native void setenv(String name, String value);
    static native boolean startServer(String socket, int width, int height, int scale, int mmX, int mmY, int refreshMhz);
    /** Runs the program until it ends. */
    static native int run(String library, String[] args);
    /** Opens pictures or a folder in the program, which does it when it is ready. False while the program is still being loaded. */
    static native boolean open(String[] paths);
    /** Where photos are, a line with name, tab and path each; empty without access to all files. */
    static native void storage(String places);
    static native void setSurface(Surface surface);
    static native void resize(int width, int height, int scale, int refreshMhz);
    static native void touch(int what, int id, float x, float y, long time);
    static native void pen(float x, float y, float pressure, float tilt, float direction, int flags, long time);
    static native void penOut(long time);
    static native void pointerMove(float x, float y, long time);
    static native void pointerButton(int button, boolean pressed, long time);
    static native void pointerScroll(float x, float y, long time);
    /** Two fingers on a trackpad moved by x and y. */
    static native void padScroll(int what, float x, float y, long time);
    /** Two fingers on a trackpad are this much further apart than at the last call. */
    static native void padPinch(int what, float scale, long time);
    static native void pointerLeave();
    static native void key(int code, boolean pressed, long time);
    static native void text(int what, String text);
    static native void covered(int height);
    static native void closeWindow();

    static final int DOWN = 0, MOVE = 1, UP = 2, FRAME = 3, CANCEL = 4;
    static final int TYPED = 0, COMPOSING = 1, CLIPBOARD = 2;

    @SuppressWarnings("unused")
    private static void onKeyboard(boolean show, boolean digits) {
        Listener l = listener;
        if (l != null) l.keyboard(show, digits);
    }

    @SuppressWarnings("unused")
    private static void onClipboard(String text) {
        Listener l = listener;
        if (l != null) l.clipboard(text);
    }

    @SuppressWarnings("unused")
    private static void onCursor(int[] pixels, int kind, int width, int height, int x, int y) {
        Listener l = listener;
        if (l != null) l.cursor(pixels, kind, width, height, x, y);
    }

    @SuppressWarnings("unused")
    private static void onTitle(String title) {}

    @SuppressWarnings("unused")
    private static void onFinished() {}

    @SuppressWarnings("unused")
    private static void onOpenUri(String uri) {
        Listener l = listener;
        if (l != null) l.openUri(uri);
    }

    @SuppressWarnings("unused")
    private static void onShare(String[] paths) {
        Listener l = listener;
        if (l != null) l.share(paths);
    }

    @SuppressWarnings("unused")
    private static void onSaved(String path) {
        Listener l = listener;
        if (l != null) l.saved(path);
    }

    @SuppressWarnings("unused")
    private static void onBusy(boolean busy) {
        Listener l = listener;
        if (l != null) l.busy(busy);
    }

    @SuppressWarnings("unused")
    private static void onPick() {
        Listener l = listener;
        if (l != null) l.pick();
    }

    private Native() {}
}
