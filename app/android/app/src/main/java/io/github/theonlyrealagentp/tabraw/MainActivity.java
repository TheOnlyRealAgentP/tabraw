package io.github.theonlyrealagentp.tabraw;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.ClipData;
import android.content.ClipDescription;
import android.content.ClipboardManager;
import android.content.Intent;
import android.database.Cursor;
import android.graphics.Insets;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Environment;
import android.os.storage.StorageManager;
import android.os.storage.StorageVolume;
import android.provider.DocumentsContract;
import android.provider.MediaStore;
import android.provider.OpenableColumns;
import android.system.Os;
import android.util.Log;
import android.view.Display;
import android.view.View;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.WindowManager;
import android.widget.FrameLayout;

import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.StandardCopyOption;
import java.security.KeyStore;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Locale;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/** The one window: starts the display server and the program in it, and keeps both when Android rebuilds this activity. */
public class MainActivity extends Activity implements Native.Listener {
    private static final String TAG = "tabraw";
    private static boolean started;

    private Screen screen;
    private KeyBar keys;
    private ClipboardManager clipboard;
    /** What darktable's main() returns when it wants to be started again. */
    private static final int RESTART = 75, PICK = 2;
    private long clipSeen;
    private String clipOwn = "";

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        if (!SetupActivity.isReady(this)) {
            // Started from "recents" after an update: unpack first.
            startActivity(new Intent(this, SetupActivity.class));
            finish();
            return;
        }
        Native.listener = this;
        clipboard = getSystemService(ClipboardManager.class);
        screen = new Screen(this, this::sized);
        keys = new KeyBar(this, screen);
        FrameLayout root = new FrameLayout(this);
        root.setBackgroundColor(0xff202020);
        root.addView(screen);
        root.addView(keys, keys.place());
        setContentView(root);
        root.setOnApplyWindowInsetsListener((v, insets) -> {
            // Beside the camera, and beside the bars when they are shown (DeX, split screen).
            Insets safe = insets.getInsets(WindowInsets.Type.displayCutout() | WindowInsets.Type.systemBars());
            root.setPadding(safe.left, safe.top, safe.right, safe.bottom);
            Insets keyboard = insets.getInsets(WindowInsets.Type.ime());
            if (started) Native.covered(Math.max(0, keyboard.bottom - safe.bottom));
            keys.raise(Math.max(0, keyboard.bottom - safe.bottom));
            return WindowInsets.CONSUMED;
        });
        fastest();
        hideBars();
        screen.requestFocus();
        clipboard.addPrimaryClipChangedListener(this::readClipboard);
        if (started && state == null) openFrom(getIntent());
        restored = state != null;
    }

    @Override
    protected void onDestroy() {
        if (Native.listener == this) Native.listener = null;
        super.onDestroy();
    }

    @Override
    protected void onResume() {
        super.onResume();
        // The user may have been in the settings, or put in a memory card.
        StringBuilder places = new StringBuilder();
        if (Environment.isExternalStorageManager()) {
            for (StorageVolume v : getSystemService(StorageManager.class).getStorageVolumes()) {
                File at = v.getDirectory();
                if (at == null || !Environment.MEDIA_MOUNTED.equals(v.getState()) && !Environment.MEDIA_MOUNTED_READ_ONLY.equals(v.getState())) continue;
                String name = v.getDescription(this);
                places.append((name == null ? at.getName() : name).replaceAll("\\s+", " ")).append('\t').append(at.getPath()).append('\n');
            }
        }
        Native.storage(places.toString());
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        restored = false;
        openFrom(intent);
    }

    @Override
    public void onConfigurationChanged(android.content.res.Configuration config) {
        super.onConfigurationChanged(config);
        fastest();
        keys.update();
        if (started && screen.getWidth() > 0) sized(screen.getWidth(), screen.getHeight());
    }

    @Override
    public void onWindowFocusChanged(boolean focus) {
        super.onWindowFocusChanged(focus);
        if (screen == null) return;
        if (focus) {
            hideBars();
            readClipboard();
        } else {
            screen.releaseKeys();
        }
    }

    private void hideBars() {
        WindowInsetsController bars = getWindow().getInsetsController();
        if (bars == null) return;
        bars.setSystemBarsBehavior(WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
        bars.hide(WindowInsets.Type.systemBars());
    }

    /** 120 Hz where the screen has it. */
    private void fastest() {
        Display display = getDisplay();
        if (display == null) return;
        Display.Mode now = display.getMode(), best = now;
        for (Display.Mode m : display.getSupportedModes()) {
            if (m.getPhysicalWidth() == now.getPhysicalWidth() && m.getPhysicalHeight() == now.getPhysicalHeight() && m.getRefreshRate() > best.getRefreshRate()) best = m;
        }
        WindowManager.LayoutParams p = getWindow().getAttributes();
        if (p.preferredDisplayModeId != best.getModeId()) {
            p.preferredDisplayModeId = best.getModeId();
            getWindow().setAttributes(p);
        }
    }

    private int refresh() {
        Display display = getDisplay();
        return display == null ? 60000 : Math.max(30000, Math.round(display.getRefreshRate() * 1000));
    }

    /** Whole steps only: 1 or 2 for tablets. The panels need about 1150 units side by side. */
    private int scaleFor(int width) {
        float wanted = getResources().getDisplayMetrics().densityDpi / 160f;
        return Math.max(1, Math.min(Math.round(wanted), Math.max(1, width / 1150)));
    }

    private void sized(int width, int height) {
        int scale = scaleFor(width);
        if (started) {
            Native.resize(width, height, scale, refresh());
            return;
        }
        started = true;
        try {
            environment(scale);
        } catch (Exception e) {
            failed(e.toString());
            return;
        }
        float dpi = getResources().getDisplayMetrics().densityDpi;
        if (!Native.startServer("w", width, height, scale, Math.round(width / dpi * 25.4f), Math.round(height / dpi * 25.4f), refresh())) {
            failed("display server");
            return;
        }
        List<String> args = arguments();
        String library = getApplicationInfo().nativeLibraryDir + "/libdarktable_main.so";
        // The program expects the large stack that a main thread has on Linux.
        new Thread(null, () -> {
            int result = Native.run(library, args.toArray(new String[0]));
            Log.i(TAG, "The program ended with " + result);
            if (result == 0) {
                runOnUiThread(this::finishAndRemoveTask);
                android.os.SystemClock.sleep(400);
                leave();
            } else if (result == RESTART) {
                startActivity(new Intent(this, RestartActivity.class).putExtra("pid", android.os.Process.myPid())
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TASK));
                return;
            }
            MainActivity now = (MainActivity) Native.listener;
            if (now != null) now.runOnUiThread(() -> now.failed("code " + result));
        }, "darktable", 64L << 20).start();
        openFrom(getIntent());
    }

    /** Without the cleaning up that Android's own threads would trip over. */
    private static void leave() {
        android.os.Process.killProcess(android.os.Process.myPid());
    }

    private void failed(String why) {
        Log.e(TAG, "Not started: " + why);
        new AlertDialog.Builder(this).setTitle(R.string.failed_title).setMessage(getString(R.string.failed, why)).setCancelable(false)
            .setPositiveButton(R.string.setup_close, (d, w) -> {
                finishAndRemoveTask();
                leave();
            }).show();
    }

    // Where the program finds its files

    private File runtime() {
        return SetupActivity.extractDir(this);
    }

    private File home() {
        return new File(getFilesDir(), "home");
    }

    private static File folder(File f) throws IOException {
        return Files.createDirectories(f.toPath()).toFile();
    }

    private static void write(File f, String text) throws IOException {
        Files.write(f.toPath(), text.getBytes(StandardCharsets.UTF_8));
    }

    private void environment(int scale) throws Exception {
        File run = runtime(), home = folder(home()), share = new File(run, "share");
        File config = folder(new File(home, ".config")), sockets = folder(new File(getCacheDir(), "run")), temp = folder(new File(getCacheDir(), "tmp"));
        String libs = getApplicationInfo().nativeLibraryDir;
        Files.deleteIfExists(new File(sockets, "w").toPath());
        Files.deleteIfExists(new File(sockets, "w.lock").toPath());
        linkPlugins(libs);

        File gio = folder(new File(run, "gio"));
        link(new File(gio, "libgioopenssl.so"), libs + "/libgioopenssl.so");
        write(new File(run, "loaders.cache"), "\"" + libs + "/libpixbufloader-svg.so\"\n\"svg\" 6 \"gdk-pixbuf\" \"Scalable Vector Graphics\" \"LGPL\"\n"
            + "\"image/svg+xml\" \"image/svg\" \"image/svg-xml\" \"image/vnd.adobe.svg+xml\" \"text/xml-svg\" \"image/svg+xml-compressed\" \"\"\n"
            + "\"svg\" \"svgz\" \"svg.gz\" \"\"\n\" <svg\" \"*    \" 100\n\" <!DOCTYPE svg\" \"*             \" 100\n\n");
        write(new File(config, "user-dirs.dirs"), userFolders());
        File certificates = new File(folder(new File(share, "curl")), "curl-ca-bundle.crt");
        if (!certificates.isFile()) certificates(certificates);

        // Text a little smaller or larger where the screen lies between two whole steps.
        int dpi = Math.round(96f * Math.max(0.9f, Math.min(1.5f, getResources().getDisplayMetrics().densityDpi / 160f / scale)));
        File gtk = folder(new File(config, "gtk-3.0"));
        write(new File(gtk, "settings.ini"), "[Settings]\ngtk-icon-theme-name=Adwaita\ngtk-cursor-theme-name=Adwaita\ngtk-font-name=Roboto 10\ngtk-xft-dpi=" + dpi * 1024
            + "\ngtk-xft-antialias=1\ngtk-xft-hinting=0\ngtk-enable-animations=1\ngtk-application-prefer-dark-theme=1\n");
        File settings = new File(folder(new File(config, "darktable")), "darktablerc");
        // darktable itself decides if this tablet's graphics chip is one to trust (common/opencl.c).
        // A finger hovers over nothing, so stars and labels go to the selected photos; two fingers on a trackpad move a panel, not a slider.
        if (!settings.isFile()) write(settings, "opencl=TRUE\nmin_center_width=420\nplugins/lighttable/act_on=FALSE\ndarkroom/ui/sidebar_scroll_default=TRUE\n"
            // Stars and labels stay visible: nothing hovers.
            + "plugins/lighttable/overlays/1/1=3\nplugins/lighttable/overlays/1/2=3\nplugins/lighttable/overlays/3/1=3\nplugins/lighttable/overlays/3/2=3\n"
            // More room for photos: the time line at the bottom opens with its arrow. The way to add photos is open from the start.
            + "lighttable/ui/1/bottom_visible=FALSE\nplugins/lighttable/import/expanded=TRUE\n");

        Locale locale = getResources().getConfiguration().getLocales().get(0);
        String[][] env = {
            {"HOME", home.getPath()}, {"XDG_RUNTIME_DIR", sockets.getPath()}, {"XDG_CONFIG_HOME", config.getPath()}, {"XDG_CACHE_HOME", folder(new File(home, ".cache")).getPath()},
            {"XDG_DATA_HOME", folder(new File(home, ".local/share")).getPath()}, {"XDG_DATA_DIRS", share.getPath()}, {"TMPDIR", temp.getPath()},
            {"WAYLAND_DISPLAY", "w"}, {"GDK_BACKEND", "wayland"}, {"GTK_IM_MODULE", "wayland"}, {"XKB_CONFIG_ROOT", new File(run, "xkb").getPath()},
            {"XCURSOR_PATH", new File(share, "icons").getPath()}, {"GSETTINGS_SCHEMA_DIR", new File(share, "glib-2.0/schemas").getPath()}, {"GSETTINGS_BACKEND", "keyfile"},
            {"GDK_PIXBUF_MODULE_FILE", new File(run, "loaders.cache").getPath()}, {"FONTCONFIG_FILE", new File(run, "fonts.conf").getPath()},
            {"GIO_MODULE_DIR", gio.getPath()}, {"SSL_CERT_FILE", certificates.getPath()}, {"NO_AT_BRIDGE", "1"},
            // No message bus here. Without an address GLib starts a program to look for one, which never answers.
            {"DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent"}, {"DBUS_SYSTEM_BUS_ADDRESS", "unix:path=/nonexistent"},
            // Android decides which cores an app gets, and changes it while the app runs.
            {"KMP_AFFINITY", "disabled"},
            {"TZ", java.util.TimeZone.getDefault().getID()}, {"TZDIR", timeZone(java.util.TimeZone.getDefault().getID()).getPath()},
            {"LANG", locale.getLanguage() + "_" + locale.getCountry() + ".UTF-8"},
        };
        for (String[] e : env) Native.setenv(e[0], e[1]);
        if (android.os.Build.SUPPORTED_ABIS[0].startsWith("x86")) Native.setenv("TABRAW_NO_SHELL", "1");
    }

    /** Android has all time zones in one file. GLib wants a folder with a file for each, and only needs this one. */
    private File timeZone(String id) throws IOException {
        File folder = folder(new File(getFilesDir(), "zoneinfo"));
        String zones = "/apex/com.android.tzdata/etc/tz/";
        if (!new File(zones, "tzdata").canRead()) zones += "versioned/" + (Build.VERSION.SDK_INT >= 36 ? 9 : 8) + "/";
        try (java.io.RandomAccessFile all = new java.io.RandomAccessFile(zones + "tzdata", "r")) {
            all.seek(12); // "tzdata2026a" and a zero
            int index = all.readInt(), data = all.readInt();
            byte[] name = new byte[40];
            for (all.seek(index); all.getFilePointer() < data; ) {
                all.readFully(name);
                int start = all.readInt(), length = all.readInt();
                all.readInt();
                if (!new String(name, StandardCharsets.UTF_8).trim().equals(id)) continue;
                byte[] zone = new byte[length];
                all.seek(data + (long) start);
                all.readFully(zone);
                File file = new File(folder, id);
                file.getParentFile().mkdirs();
                Files.write(file.toPath(), zone);
                break;
            }
        } catch (Exception e) {
            Log.w("tabraw", "No time zone data: times are shown in UTC", e);
        }
        return folder;
    }

    /** Android keeps all libraries in one folder; the program looks for its plug-ins in several. */
    private void linkPlugins(String libs) throws Exception {
        File root = new File(runtime(), "lib/darktable");
        for (String line : Files.readAllLines(new File(runtime(), "plugins.txt").toPath())) {
            String[] part = line.split(" ");
            File at = new File(root, part[0]);
            folder(at.getParentFile());
            link(at, libs + "/" + part[1]);
        }
    }

    private static void link(File at, String target) throws Exception {
        try {
            if (target.equals(Os.readlink(at.getPath()))) return;
        } catch (android.system.ErrnoException e) {
            // Not there yet.
        }
        Files.deleteIfExists(at.toPath());
        Os.symlink(target, at.getPath());
    }

    private String userFolders() {
        StringBuilder s = new StringBuilder();
        String[][] all = {{"PICTURES", Environment.DIRECTORY_PICTURES}, {"DOWNLOAD", Environment.DIRECTORY_DOWNLOADS}, {"DOCUMENTS", Environment.DIRECTORY_DOCUMENTS},
            {"MUSIC", Environment.DIRECTORY_MUSIC}, {"VIDEOS", Environment.DIRECTORY_MOVIES}};
        for (String[] a : all) s.append("XDG_").append(a[0]).append("_DIR=\"").append(folderFor(a[1])).append("\"\n");
        return s.append("XDG_DESKTOP_DIR=\"").append(folderFor(Environment.DIRECTORY_DOWNLOADS)).append("\"\n").toString();
    }

    private String folderFor(String kind) {
        if (Environment.isExternalStorageManager()) return Environment.getExternalStoragePublicDirectory(kind).getPath();
        return library().getPath();
    }

    /** The certificates Android trusts, for map tiles and web albums. */
    private static void certificates(File out) throws Exception {
        KeyStore store = KeyStore.getInstance("AndroidCAStore");
        store.load(null);
        StringBuilder s = new StringBuilder();
        java.util.Base64.Encoder encoder = java.util.Base64.getMimeEncoder(64, new byte[] {'\n'});
        for (String name : Collections.list(store.aliases())) {
            java.security.cert.Certificate c = store.getCertificate(name);
            if (c != null) s.append("-----BEGIN CERTIFICATE-----\n").append(encoder.encodeToString(c.getEncoded())).append("\n-----END CERTIFICATE-----\n");
        }
        write(out, s.toString());
    }

    private List<String> arguments() {
        File run = runtime(), home = home();
        List<String> a = new ArrayList<>(List.of("darktable",
            "--datadir", new File(run, "share/darktable").getPath(), "--moduledir", new File(run, "lib/darktable").getPath(), "--localedir", new File(run, "share/locale").getPath(),
            "--configdir", new File(home, ".config/darktable").getPath(), "--cachedir", new File(home, ".cache/darktable").getPath(), "--tmpdir", new File(getCacheDir(), "tmp").getPath()));
        // Test builds only: more arguments, one per line, such as "-d" and "opencl".
        File more = new File(home, "arguments");
        if ((getApplicationInfo().flags & android.content.pm.ApplicationInfo.FLAG_DEBUGGABLE) != 0 && more.isFile()) {
            try {
                a.addAll(Files.readAllLines(more.toPath()));
            } catch (IOException e) {
                Log.w(TAG, "No more arguments", e);
            }
        }
        return a;
    }

    // Pictures from other apps

    private static final ExecutorService copying = Executors.newSingleThreadExecutor();
    /** Android ended the app and brings it back: what it was opened with may be out of reach by now, which is no news. */
    private boolean restored = false;

    @SuppressWarnings("deprecation")
    private void openFrom(Intent intent) {
        List<Uri> uris = new ArrayList<>();
        try {
            if (intent == null || intent.getAction() == null) return;
            switch (intent.getAction()) {
                case Intent.ACTION_VIEW: case Intent.ACTION_EDIT:
                    if (intent.getData() != null) uris.add(intent.getData());
                    break;
                case Intent.ACTION_SEND: {
                    Uri uri = intent.getParcelableExtra(Intent.EXTRA_STREAM);
                    if (uri != null) uris.add(uri);
                    break;
                }
                case Intent.ACTION_SEND_MULTIPLE: {
                    List<Uri> list = intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM);
                    if (list != null) uris.addAll(list);
                    break;
                }
            }
        } catch (RuntimeException e) {
            Log.w(TAG, "Unreadable request from another app", e);
        }
        open(uris, restored);
    }

    /** Copies what can't be used in place, away from the main thread: a card full of raw photos takes a while. */
    private void open(List<Uri> uris, boolean quiet) {
        if (uris.isEmpty()) return;
        if (uris.size() > 3) say(R.string.opening);
        busy(true);
        copying.execute(() -> {
            List<String> files = new ArrayList<>();
            int missing = 0;
            for (Uri uri : uris) {
                try {
                    if (uri == null) continue;
                    String file = fileFor(uri);
                    // Edits made elsewhere come along by lying next to their photo.
                    if (!file.toLowerCase(Locale.ROOT).endsWith(".xmp")) files.add(file);
                } catch (Exception e) {
                    Log.w(TAG, "Could not open " + uri, e);
                    missing++;
                }
            }
            busy(false);
            if (missing > 0 && !quiet) say(uris.size() == 1 ? R.string.not_opened : R.string.some_not_opened);
            if (files.isEmpty()) return;
            String[] list = files.toArray(new String[0]);
            for (int i = 0; i < 600 && !Native.open(list); i++) android.os.SystemClock.sleep(100);
        });
    }

    private void say(int text) {
        runOnUiThread(() -> android.widget.Toast.makeText(this, text, android.widget.Toast.LENGTH_LONG).show());
    }

    @Override
    @SuppressWarnings("deprecation")
    public void pick() {
        // Several drives and clouds don't know raw photos and call them just bytes.
        Intent pick = new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*")
            .putExtra(Intent.EXTRA_MIME_TYPES, new String[] {"image/*", "application/octet-stream", "application/rdf+xml", "text/xml", "application/xml"})
            .putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true);
        runOnUiThread(() -> {
            try {
                startActivityForResult(pick, PICK);
            } catch (RuntimeException e) {
                Log.w(TAG, "No window for choosing files", e);
            }
        });
    }

    @Override
    protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        if (request != PICK || result != RESULT_OK || data == null) return;
        List<Uri> uris = new ArrayList<>();
        ClipData several = data.getClipData();
        if (several != null) for (int i = 0; i < several.getItemCount(); i++) uris.add(several.getItemAt(i).getUri());
        else if (data.getData() != null) uris.add(data.getData());
        open(uris, false);
    }

    /** Where copies go. Without access to all files, an app can still keep any kind of file in Documents. */
    private File library() {
        boolean all = Environment.isExternalStorageManager();
        File to = new File(Environment.getExternalStoragePublicDirectory(all ? Environment.DIRECTORY_PICTURES : Environment.DIRECTORY_DOCUMENTS), "TabRaw");
        if (to.isDirectory() || to.mkdirs()) return to;
        File own = getExternalFilesDir(Environment.DIRECTORY_PICTURES);
        return own == null ? new File(home(), "Pictures") : own;
    }

    /** The picture itself where it can be reached, so that edits stay with it; otherwise a copy in the app's folder. */
    private String fileFor(Uri uri) throws IOException {
        if ("file".equals(uri.getScheme())) {
            File f = new File(String.valueOf(uri.getPath())).getCanonicalFile();
            if (!f.canRead() || f.toPath().startsWith(getDataDir().getCanonicalFile().toPath())) throw new IOException("not readable");
            return f.getPath();
        }
        if (Environment.isExternalStorageManager() && DocumentsContract.isDocumentUri(this, uri)) {
            try {
                Uri media = MediaStore.getMediaUri(this, uri);
                if (media != null) uri = media;
            } catch (RuntimeException e) {
                // From a cloud, or a drive that Android has not looked through.
            }
        }
        String name = null;
        String[] columns = {MediaStore.MediaColumns.DATA, OpenableColumns.DISPLAY_NAME};
        for (String column : columns) {
            try (Cursor c = getContentResolver().query(uri, new String[] {column}, null, null, null)) {
                String value = c != null && c.moveToFirst() ? c.getString(0) : null;
                if (value == null) continue;
                if (!column.equals(MediaStore.MediaColumns.DATA)) {
                    name = new File(value).getName();
                } else if (Environment.isExternalStorageManager() && new File(value).canRead() && value.startsWith("/storage/")) {
                    return value;
                }
            } catch (RuntimeException e) {
                // Many apps offer only one of the two.
            }
        }
        if (name == null || name.isEmpty()) name = "picture";
        File to = folder(library()), file = new File(to, name), part = new File(getCacheDir(), "arriving");
        try (InputStream in = getContentResolver().openInputStream(uri)) {
            if (in == null) throw new IOException("empty");
            Files.copy(in, part.toPath(), StandardCopyOption.REPLACE_EXISTING);
            for (int i = 1; file.exists() && !same(file, part); i++) {
                int dot = name.lastIndexOf('.');
                file = new File(to, dot > 0 ? name.substring(0, dot) + "-" + i + name.substring(dot) : name + "-" + i);
            }
            if (!file.exists()) {
                try {
                    Files.copy(part.toPath(), file.toPath());
                } catch (IOException e) {
                    file.delete(); // no room for all of it
                    throw e;
                }
            }
        } finally {
            part.delete();
        }
        return file.getPath();
    }

    private static boolean same(File a, File b) throws IOException {
        // One from before the app was installed anew can't be read any more.
        if (a.length() != b.length() || !a.canRead()) return false;
        try (InputStream x = new java.io.BufferedInputStream(Files.newInputStream(a.toPath()), 1 << 16);
             InputStream y = new java.io.BufferedInputStream(Files.newInputStream(b.toPath()), 1 << 16)) {
            for (int c; (c = x.read()) >= 0; ) if (c != y.read()) return false;
        }
        return true;
    }

    // What the program asks for

    @Override
    public void keyboard(boolean show, boolean digits) {
        runOnUiThread(() -> screen.keyboard(show, digits));
    }

    @Override
    public void cursor(int[] pixels, int kind, int width, int height, int x, int y) {
        runOnUiThread(() -> screen.setCursor(pixels, kind, width, height, x, y));
    }

    @Override
    public void clipboard(String text) {
        runOnUiThread(() -> {
            clipOwn = text;
            clipboard.setPrimaryClip(ClipData.newPlainText("TabRaw", text));
        });
    }

    /** Android tells the user whenever an app reads the clipboard, so only do that when something new is on it. */
    private void readClipboard() {
        if (!started || !hasWindowFocus() || !clipboard.hasPrimaryClip()) return;
        ClipDescription what = clipboard.getPrimaryClipDescription();
        if (what == null || what.getTimestamp() == clipSeen || !what.hasMimeType("text/*")) return;
        clipSeen = what.getTimestamp();
        ClipData clip = clipboard.getPrimaryClip();
        CharSequence text = clip == null || clip.getItemCount() == 0 ? null : clip.getItemAt(0).coerceToText(this);
        if (text == null || text.length() >= 1 << 20 || clipOwn.contentEquals(text)) return;
        clipOwn = "";
        Native.text(Native.CLIPBOARD, text.toString());
    }

    @Override
    public void openUri(String uri) {
        runOnUiThread(() -> {
            try {
                startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(uri)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
            } catch (RuntimeException e) {
                Log.w(TAG, "No app opens " + uri, e);
            }
        });
    }

    /** Hands exported pictures to Android's share sheet: Quick Share, mail, messages. */
    @Override
    public void busy(boolean busy) {
        runOnUiThread(() -> {
            int keepOn = android.view.WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON;
            if (busy) getWindow().addFlags(keepOn);
            else getWindow().clearFlags(keepOn);
        });
    }

    @Override
    public void saved(String path) {
        android.media.MediaScannerConnection.scanFile(getApplicationContext(), new String[] {path}, null, null);
    }

    @Override
    public void share(String[] paths) {
        ArrayList<Uri> uris = new ArrayList<>();
        try {
            File shared = folder(new File(getCacheDir(), ShareProvider.FOLDER));
            File[] old = shared.listFiles();
            if (old != null) for (File f : old) f.delete();
            for (String p : paths) {
                File from = new File(p), to = new File(shared, from.getName());
                Files.copy(from.toPath(), to.toPath(), StandardCopyOption.REPLACE_EXISTING);
                uris.add(ShareProvider.uriFor(this, to));
            }
        } catch (IOException e) {
            Log.e(TAG, "Not shared", e);
        }
        runOnUiThread(() -> {
            if (uris.isEmpty()) return;
            Intent send = new Intent(uris.size() == 1 ? Intent.ACTION_SEND : Intent.ACTION_SEND_MULTIPLE).setType("image/*").addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
            if (uris.size() == 1) send.putExtra(Intent.EXTRA_STREAM, uris.get(0));
            else send.putParcelableArrayListExtra(Intent.EXTRA_STREAM, uris);
            ClipData clip = ClipData.newRawUri(null, uris.get(0));
            for (int i = 1; i < uris.size(); i++) clip.addItem(new ClipData.Item(uris.get(i)));
            send.setClipData(clip);
            startActivity(Intent.createChooser(send, null));
        });
    }
}
