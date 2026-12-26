package io.github.theonlyrealagentp.tabraw;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.Intent;
import android.content.SharedPreferences;
import android.net.Uri;
import android.os.Bundle;
import android.os.Environment;
import android.provider.Settings;
import android.util.Log;
import android.view.View;
import android.widget.ProgressBar;

import java.io.BufferedOutputStream;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.zip.ZipEntry;
import java.util.zip.ZipInputStream;

/**
 * The first thing that opens: unpacks the runtime files after an install or update, asks once about
 * file access, then hands over to {@link MainActivity} with whatever file it was started with.
 *
 * Unpacking takes several seconds, so it runs in the background with a progress bar. On the main
 * thread Android would offer to close the app.
 */
public class SetupActivity extends Activity {
    private static final String LOG_TAG = "tabraw";
    private static final String RUNTIME_ZIP = "runtime.zip";
    private static final String EXTRACT_DIR = "extract";
    private static final String PREFS = "setup";
    private static final String ASKED_FILES = "asked_files";
    private static final int REQUEST_FILES = 1;

    private boolean gone = false;

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        if (isReady(this)) {
            askForFilesOnce();
            return;
        }
        setContentView(R.layout.setup);
        unpackInBackground();
    }

    @Override
    protected void onDestroy() {
        gone = true;
        super.onDestroy();
    }

    static File extractDir(Activity activity) {
        return new File(activity.getFilesDir(), EXTRACT_DIR);
    }

    /* Changes when the app is installed or updated, and only then. */
    private static String stamp(Activity activity) {
        try {
            return Long.toString(activity.getPackageManager()
                .getPackageInfo(activity.getPackageName(), 0).lastUpdateTime);
        }
        catch (Exception e) {
            return "";
        }
    }

    static boolean isReady(Activity activity) {
        File stampFile = new File(activity.getFilesDir(), ".extract_stamp");
        try {
            return extractDir(activity).isDirectory() && stampFile.isFile() && stamp(activity).equals(
                new String(Files.readAllBytes(stampFile.toPath()), StandardCharsets.UTF_8));
        }
        catch (IOException e) {
            return false;
        }
    }

    private static Thread worker = null;
    private static volatile int percent = 0;
    private static volatile Exception failure = null;

    private void unpackInBackground() {
        /* One worker for the whole process: turning the screen must not start a second one. */
        synchronized (SetupActivity.class) {
            if (worker == null || !worker.isAlive()) {
                failure = null;
                percent = 0;
                final Activity app = this;
                worker = new Thread(() -> {
                    try {
                        unpack(app);
                    }
                    catch (Exception e) {
                        Log.e(LOG_TAG, "Unpacking the runtime files failed", e);
                        failure = e;
                    }
                }, "unpack");
                worker.start();
            }
        }
        final ProgressBar bar = findViewById(R.id.setup_progress);
        bar.postDelayed(new Runnable() {
            @Override
            public void run() {
                if (gone) {
                    return;
                }
                bar.setProgress(percent);
                if (worker.isAlive()) {
                    bar.postDelayed(this, 50);
                }
                else if (failure == null && isReady(SetupActivity.this)) {
                    bar.setProgress(100);
                    askForFilesOnce();
                }
                else {
                    showFailure();
                }
            }
        }, 50);
    }

    private void showFailure() {
        new AlertDialog.Builder(this)
            .setTitle(R.string.setup_failed_title)
            .setMessage(getString(R.string.setup_failed, failure == null ? "" : failure.getMessage()))
            .setCancelable(false)
            .setPositiveButton(R.string.setup_retry, (d, w) -> unpackInBackground())
            .setNegativeButton(R.string.setup_close, (d, w) -> finish())
            .show();
    }

    private static void unpack(Activity activity) throws IOException {
        File files = activity.getFilesDir();
        File target = extractDir(activity);
        File fresh = new File(files, EXTRACT_DIR + ".new");
        Files.deleteIfExists(new File(files, ".extract_stamp").toPath());
        deleteRecursive(fresh);
        /* Before unpacking, as there may not be room for both. Settings live in "home", not here. */
        deleteRecursive(target);

        long total, done = 0;
        try (android.content.res.AssetFileDescriptor fd = activity.getAssets().openFd(RUNTIME_ZIP)) {
            total = Math.max(1, fd.getLength());
        }
        String root = fresh.getCanonicalPath() + File.separator;
        byte[] buffer = new byte[1 << 16];
        try (CountingStream raw = new CountingStream(activity.getAssets().open(RUNTIME_ZIP));
             ZipInputStream zip = new ZipInputStream(raw)) {
            for (ZipEntry entry; (entry = zip.getNextEntry()) != null; ) {
                File out = new File(fresh, entry.getName());
                if (!(out.getCanonicalPath() + File.separator).startsWith(root)) {
                    throw new IOException("Unexpected path " + entry.getName());
                }
                File dir = entry.isDirectory() ? out : out.getParentFile();
                if (!dir.isDirectory() && !dir.mkdirs()) {
                    throw new IOException("Could not create " + dir);
                }
                if (entry.isDirectory()) {
                    continue;
                }
                try (OutputStream stream = new BufferedOutputStream(new FileOutputStream(out), 1 << 16)) {
                    for (int n; (n = zip.read(buffer)) > 0; ) {
                        stream.write(buffer, 0, n);
                    }
                }
                percent = (int) Math.min(99, raw.count * 100 / total);
            }
        }
        if (!fresh.renameTo(target)) {
            throw new IOException("Could not rename " + fresh);
        }
        /* Written last, so an interrupted run leaves no stamp and starts over the next time. */
        Files.write(new File(files, ".extract_stamp").toPath(),
                    stamp(activity).getBytes(StandardCharsets.UTF_8));
    }

    private static class CountingStream extends java.io.FilterInputStream {
        long count = 0;

        CountingStream(InputStream in) {
            super(in);
        }

        @Override
        public int read() throws IOException {
            int b = super.read();
            count += b < 0 ? 0 : 1;
            return b;
        }

        @Override
        public int read(byte[] b, int off, int len) throws IOException {
            int n = super.read(b, off, len);
            count += Math.max(0, n);
            return n;
        }
    }

    private static void deleteRecursive(File file) throws IOException {
        File[] children = Files.isSymbolicLink(file.toPath()) ? null : file.listFiles();
        if (children != null) {
            for (File child : children) {
                deleteRecursive(child);
            }
        }
        Files.deleteIfExists(file.toPath());
    }

    /* The program opens files by path, and writes its edits next to the photos. Asked once,
     * with the reason first; "Not now" is respected and can be changed in Android's settings. */
    private void askForFilesOnce() {
        SharedPreferences prefs = getSharedPreferences(PREFS, MODE_PRIVATE);
        if (Environment.isExternalStorageManager() || prefs.getBoolean(ASKED_FILES, false)) {
            openProgram();
            return;
        }
        new AlertDialog.Builder(this)
            .setTitle(R.string.files_title)
            .setMessage(R.string.files_reason)
            .setCancelable(false)
            .setPositiveButton(R.string.files_allow, (d, w) -> {
                prefs.edit().putBoolean(ASKED_FILES, true).apply();
                try {
                    startActivityForResult(
                        new Intent(Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION,
                                   Uri.parse("package:" + getPackageName())), REQUEST_FILES);
                }
                catch (Exception e) {
                    Log.w(LOG_TAG, "No settings page for file access", e);
                    openProgram();
                }
            })
            .setNegativeButton(R.string.files_later, (d, w) -> {
                prefs.edit().putBoolean(ASKED_FILES, true).apply();
                openProgram();
            })
            .show();
    }

    @Override
    protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        if (request == REQUEST_FILES) {
            openProgram();
        }
    }

    private void openProgram() {
        if (gone || isFinishing()) {
            return;
        }
        Intent in = getIntent();
        Intent out = new Intent(this, MainActivity.class);
        if (in != null && !Intent.ACTION_MAIN.equals(in.getAction())) {
            out.setAction(in.getAction()).setDataAndType(in.getData(), in.getType());
            if (in.getExtras() != null) {
                out.putExtras(in.getExtras());
            }
            out.setClipData(in.getClipData());
            out.addFlags(in.getFlags() & Intent.FLAG_GRANT_READ_URI_PERMISSION);
        }
        startActivity(out);
        finish();
        overridePendingTransition(0, 0);
    }
}
