package app.clipbook;

import android.content.ContentValues;
import android.content.Context;
import android.content.Intent;
import android.database.Cursor;
import android.net.Uri;
import android.provider.OpenableColumns;
import android.os.Build;
import android.os.Bundle;
import android.os.Environment;
import android.provider.MediaStore;
import android.widget.Toast;
import android.os.Process;
import android.os.SystemClock;
import android.os.VibrationEffect;
import android.os.Vibrator;
import android.os.VibratorManager;
import android.util.Log;
import android.view.KeyEvent;
import android.view.View;

import androidx.activity.OnBackPressedCallback;
import androidx.core.content.FileProvider;
import androidx.core.graphics.Insets;
import androidx.core.view.ViewCompat;
import androidx.core.view.WindowInsetsCompat;

import com.google.androidgamesdk.GameActivity;

import java.io.File;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;

/**
 * Casca Android do ClipBook. Todo o app roda em Rust (libclipbook.so).
 *
 * Responsabilidade daqui: quando o usuário abre um .fc/.clipbook com o
 * ClipBook, compartilha um áudio ou escolhe um no seletor, copiar o arquivo
 * para files/clipbook/entrada/. O Rust olha essa pasta e usa o que aparecer.
 */
public class MainActivity extends GameActivity {

    /**
     * O lado Rust (winit/eframe) só consegue se ligar a UMA Activity por processo.
     * Se o Android criar uma segunda instância no mesmo processo (relançar a
     * tarefa, abrir um arquivo com o app aberto...), reiniciamos o processo
     * limpo pela ReinicioActivity. O projeto é salvo sozinho a cada mudança.
     */
    private static boolean nativoEmUso = false;

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        receber(getIntent());
        if (nativoEmUso) {
            // o pedido vem antes: o super.onCreate espera a Activity antiga terminar, e se ela
            // ainda estava abrindo essa espera não acaba nunca (tela preta)
            Intent r = new Intent(this, ReinicioActivity.class);
            r.putExtra(ReinicioActivity.EXTRA_PID, Process.myPid());
            r.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
            startActivity(r);
            super.onCreate(savedInstanceState);
            finish();
            return;
        }
        nativoEmUso = true;
        super.onCreate(savedInstanceState);
        afastarDasBarras();
        getOnBackPressedDispatcher().addCallback(this, new OnBackPressedCallback(true) {
            @Override
            public void handleOnBackPressed() {
                avisarVoltar();
            }
        });
    }

    /** Avisa o lado Rust que o app saiu da tela (ou voltou): o gravador fecha o microfone na hora. */
    private static native void avisarPausa(boolean pausado);

    private static void avisarPausaSeguro(boolean pausado) {
        try {
            avisarPausa(pausado);
        } catch (UnsatisfiedLinkError e) {
            // a biblioteca ainda não carregou
        }
    }

    @Override
    protected void onPause() {
        avisarPausaSeguro(true);
        super.onPause();
    }

    @Override
    protected void onResume() {
        super.onResume();
        avisarPausaSeguro(false);
    }

    private boolean avisando = false;

    /**
     * O voltar nunca fecha o app: vira a tecla BACK para o lado Rust, que desfaz
     * uma coisa aberta por vez. Nos Androids antigos a tecla já chega lá sozinha;
     * nos novos só vem este aviso (gesto ou botão).
     */
    private void avisarVoltar() {
        if (avisando) return; // a tecla voltou para cá sem ninguém usar
        avisando = true;
        try {
            long t = SystemClock.uptimeMillis();
            onKeyDown(KeyEvent.KEYCODE_BACK, new KeyEvent(t, t, KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_BACK, 0));
            onKeyUp(KeyEvent.KEYCODE_BACK, new KeyEvent(t, t, KeyEvent.ACTION_UP, KeyEvent.KEYCODE_BACK, 0));
        } finally {
            avisando = false;
        }
    }

    /**
     * Fechar espera o lado Rust terminar. Se a Activity for destruída enquanto o
     * app ainda está abrindo, essa espera pode não acabar nunca e a próxima
     * instância fica preta. Passados 4 segundos, encerramos o processo: ele abre
     * de novo do zero.
     */
    @Override
    protected void onDestroy() {
        final java.util.concurrent.CountDownLatch fechou = new java.util.concurrent.CountDownLatch(1);
        Thread vigia = new Thread(() -> {
            try {
                if (!fechou.await(4, java.util.concurrent.TimeUnit.SECONDS)) {
                    Process.killProcess(Process.myPid());
                }
            } catch (InterruptedException e) {
                // o processo já está acabando
            }
        }, "vigia-do-fechamento");
        vigia.setDaemon(true);
        vigia.start();
        super.onDestroy();
        fechou.countDown();
    }

    /**
     * No Android 15+ o app ocupa a tela inteira, por baixo da barra de status e
     * dos botões de navegação. Aqui o canvas do egui é recuado para fora delas
     * (e para cima do teclado, quando ele abre).
     */
    private void afastarDasBarras() {
        View conteudo = findViewById(android.R.id.content);
        if (conteudo == null) return;
        ViewCompat.setOnApplyWindowInsetsListener(conteudo, (v, insets) -> {
            Insets barras = insets.getInsets(WindowInsetsCompat.Type.systemBars() | WindowInsetsCompat.Type.displayCutout());
            Insets teclado = insets.getInsets(WindowInsetsCompat.Type.ime());
            v.setPadding(barras.left, barras.top, barras.right, Math.max(barras.bottom, teclado.bottom));
            return insets;
        });
        ViewCompat.requestApplyInsets(conteudo);
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        receber(intent);
    }

    private static final int PEDIDO_AUDIO = 4201;

    /** Chamado pelo Rust (JNI, outra thread): abre o seletor de arquivos de áudio. */
    @SuppressWarnings("unused")
    public void pedirAudio() {
        pedirArquivo("audio/*", "");
    }

    /** Chamado pelo Rust: abre o seletor de arquivos do tipo `mime` (ex.: "image/*").
     *  O arquivo escolhido chega pela pasta de entrada, como no áudio. */
    @SuppressWarnings("unused")
    public void pedirArquivo(String mime, String naoUsado) {
        runOnUiThread(() -> {
            Intent i = new Intent(Intent.ACTION_OPEN_DOCUMENT);
            i.addCategory(Intent.CATEGORY_OPENABLE);
            i.setType(mime);
            try {
                startActivityForResult(i, PEDIDO_AUDIO);
            } catch (Exception e) {
                Log.e("ClipBook", "Sem seletor de arquivos", e);
            }
        });
    }

    /** Chamado pelo Rust: uma vibração curta, de `ms` milésimos de segundo. */
    @SuppressWarnings("unused")
    public void vibrar(String ms, String naoUsado) {
        runOnUiThread(() -> {
            try {
                Vibrator v;
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                    v = ((VibratorManager) getSystemService(Context.VIBRATOR_MANAGER_SERVICE)).getDefaultVibrator();
                } else {
                    v = (Vibrator) getSystemService(Context.VIBRATOR_SERVICE);
                }
                if (v == null || !v.hasVibrator()) return;
                v.vibrate(VibrationEffect.createOneShot(Long.parseLong(ms), VibrationEffect.DEFAULT_AMPLITUDE));
            } catch (Exception e) {
                Log.w("ClipBook", "Sem vibração", e);
            }
        });
    }

    /** Chamado pelo Rust: abre o "Compartilhar" do Android para um arquivo exportado. */
    @SuppressWarnings("unused")
    public void compartilhar(String caminho, String mime) {
        runOnUiThread(() -> {
            try {
                Uri uri = FileProvider.getUriForFile(this, "app.clipbook.arquivos", new File(caminho));
                Intent envio = new Intent(Intent.ACTION_SEND);
                envio.setType(mime);
                envio.putExtra(Intent.EXTRA_STREAM, uri);
                envio.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
                startActivity(Intent.createChooser(envio, texto("Compartilhar animação", "Share animation")));
            } catch (Exception e) {
                Log.e("ClipBook", "Não foi possível compartilhar", e);
                Toast.makeText(this, texto("Não foi possível compartilhar", "Couldn't share"), Toast.LENGTH_LONG).show();
            }
        });
    }

    /** Chamado pelo Rust: copia o vídeo/GIF para Filmes/ClipBook ou Imagens/ClipBook. */
    @SuppressWarnings("unused")
    public void salvarNaGaleria(String caminho, String mime) {
        runOnUiThread(() -> {
            if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) {
                Toast.makeText(this, texto("Neste Android, use Compartilhar → Salvar", "On this Android version, use Share → Save"), Toast.LENGTH_LONG).show();
                return;
            }
            File origem = new File(caminho);
            if (mime.equals("application/zip")) {
                salvarImagensDoZip(origem);
                return;
            }
            boolean video = mime.startsWith("video/");
            ContentValues v = new ContentValues();
            v.put(MediaStore.MediaColumns.DISPLAY_NAME, origem.getName());
            v.put(MediaStore.MediaColumns.MIME_TYPE, mime);
            v.put(MediaStore.MediaColumns.RELATIVE_PATH,
                    (video ? Environment.DIRECTORY_MOVIES : Environment.DIRECTORY_PICTURES) + "/ClipBook");
            v.put(MediaStore.MediaColumns.IS_PENDING, 1);
            Uri colecao = video
                    ? MediaStore.Video.Media.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY)
                    : MediaStore.Images.Media.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY);
            Uri destino = getContentResolver().insert(colecao, v);
            if (destino == null) {
                Toast.makeText(this, texto("Não foi possível salvar na galeria", "Couldn't save to the gallery"), Toast.LENGTH_LONG).show();
                return;
            }
            try (InputStream in = new java.io.FileInputStream(origem);
                 OutputStream out = getContentResolver().openOutputStream(destino)) {
                if (out == null) throw new java.io.IOException("sem saída");
                byte[] buf = new byte[64 * 1024];
                int n;
                while ((n = in.read(buf)) > 0) out.write(buf, 0, n);
            } catch (Exception e) {
                Log.e("ClipBook", "Falha ao salvar na galeria", e);
                getContentResolver().delete(destino, null, null);
                Toast.makeText(this, texto("Não foi possível salvar na galeria", "Couldn't save to the gallery"), Toast.LENGTH_LONG).show();
                return;
            }
            v.clear();
            v.put(MediaStore.MediaColumns.IS_PENDING, 0);
            getContentResolver().update(destino, v, null, null);
            Toast.makeText(this, video ? texto("Salvo em Filmes/ClipBook", "Saved to Movies/ClipBook") : texto("Salvo em Imagens/ClipBook", "Saved to Pictures/ClipBook"), Toast.LENGTH_LONG).show();
        });
    }

    /** Chamado pelo Rust: a spritesheet (PNG + XML ou JSON, num zip) vai para Downloads/ClipBook. */
    @SuppressWarnings("unused")
    public void salvarSpritesheet(String caminho, String nada) {
        runOnUiThread(() -> {
            if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) {
                compartilhar(caminho, "application/zip");
                return;
            }
            int n = 0;
            Uri colecao = MediaStore.Downloads.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY);
            try (java.util.zip.ZipInputStream zip = new java.util.zip.ZipInputStream(new java.io.FileInputStream(caminho))) {
                java.util.zip.ZipEntry e;
                byte[] buf = new byte[64 * 1024];
                while ((e = zip.getNextEntry()) != null) {
                    String nome = new File(e.getName()).getName();
                    if (e.isDirectory()) continue;
                    String mime = nome.endsWith(".png") ? "image/png" : nome.endsWith(".xml") ? "text/xml" : "application/json";
                    ContentValues v = new ContentValues();
                    v.put(MediaStore.MediaColumns.DISPLAY_NAME, nome);
                    v.put(MediaStore.MediaColumns.MIME_TYPE, mime);
                    v.put(MediaStore.MediaColumns.RELATIVE_PATH, Environment.DIRECTORY_DOWNLOADS + "/ClipBook");
                    v.put(MediaStore.MediaColumns.IS_PENDING, 1);
                    Uri destino = getContentResolver().insert(colecao, v);
                    if (destino == null) throw new java.io.IOException("sem destino");
                    try (OutputStream out = getContentResolver().openOutputStream(destino)) {
                        if (out == null) throw new java.io.IOException("sem saída");
                        int k;
                        while ((k = zip.read(buf)) > 0) out.write(buf, 0, k);
                    }
                    v.clear();
                    v.put(MediaStore.MediaColumns.IS_PENDING, 0);
                    getContentResolver().update(destino, v, null, null);
                    n++;
                }
            } catch (Exception ex) {
                Log.e("ClipBook", "Falha ao salvar a spritesheet", ex);
                Toast.makeText(this, texto("Não foi possível salvar", "Couldn't save"), Toast.LENGTH_LONG).show();
                return;
            }
            Toast.makeText(this, n + texto(" arquivos salvos em Downloads/ClipBook", " files saved to Downloads/ClipBook"), Toast.LENGTH_LONG).show();
        });
    }

    /** Para o app: a escala das animações do Android (0 = Remover animações) e o idioma. */
    public String infoSistema() {
        float escala = 1f;
        try {
            escala = android.provider.Settings.Global.getFloat(getContentResolver(), android.provider.Settings.Global.ANIMATOR_DURATION_SCALE, 1f);
        } catch (Exception e) {
            Log.w("ClipBook", "sem a escala das animações", e);
        }
        // o idioma do celular (não o escolhido só para o ClipBook)
        String idioma = android.content.res.Resources.getSystem().getConfiguration().getLocales().get(0).getLanguage();
        String info = "escala=" + escala + ";idioma=" + idioma;
        // Android 13+: o idioma escolhido para o app na tela do próprio Android
        if (android.os.Build.VERSION.SDK_INT >= 33) {
            try {
                android.app.LocaleManager lm = getSystemService(android.app.LocaleManager.class);
                info += ";porapp=" + lm.getApplicationLocales().toLanguageTags();
            } catch (Exception e) {
                Log.w("ClipBook", "sem o idioma do app", e);
            }
        }
        return info;
    }

    // ------------------------------------------------------------ microfone (gravador de áudio)

    private static final int PEDIDO_MICROFONE = 4202;
    private volatile boolean pedindoMicrofone = false;

    /** Para o Rust: "ok", "pedir" (nunca perguntou), "negado" (pode perguntar de novo),
     *  "bloqueado" (o Android não mostra mais a pergunta) ou "pedindo". */
    @SuppressWarnings("unused")
    public String estadoMicrofone() {
        if (checkSelfPermission(android.Manifest.permission.RECORD_AUDIO) == android.content.pm.PackageManager.PERMISSION_GRANTED) {
            return "ok";
        }
        if (pedindoMicrofone) return "pedindo";
        if (shouldShowRequestPermissionRationale(android.Manifest.permission.RECORD_AUDIO)) return "negado";
        boolean jaPediu = getSharedPreferences("clipbook", MODE_PRIVATE).getBoolean("pediuMicrofone", false);
        return jaPediu ? "bloqueado" : "pedir";
    }

    /** Chamado pelo Rust: mostra a pergunta do Android sobre o microfone. */
    @SuppressWarnings("unused")
    public void pedirMicrofone(String nada, String nada2) {
        pedindoMicrofone = true;
        runOnUiThread(() -> {
            getSharedPreferences("clipbook", MODE_PRIVATE).edit().putBoolean("pediuMicrofone", true).apply();
            requestPermissions(new String[]{android.Manifest.permission.RECORD_AUDIO}, PEDIDO_MICROFONE);
        });
    }

    @Override
    public void onRequestPermissionsResult(int pedido, String[] permissoes, int[] resultados) {
        super.onRequestPermissionsResult(pedido, permissoes, resultados);
        if (pedido == PEDIDO_MICROFONE) pedindoMicrofone = false;
    }

    /** Chamado pelo Rust: abre a tela do ClipBook nas configurações do Android. */
    @SuppressWarnings("unused")
    public void abrirConfiguracoesApp(String nada, String nada2) {
        runOnUiThread(() -> {
            try {
                Intent i = new Intent(android.provider.Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", getPackageName(), null));
                startActivity(i);
            } catch (Exception e) {
                Log.w("ClipBook", "sem a tela de configurações", e);
            }
        });
    }

    /** Para o Rust: há fone (com fio ou Bluetooth)? Há uma ligação agora? */
    @SuppressWarnings("unused")
    public String infoAudio() {
        String fone = "";
        int modo = 0;
        try {
            android.media.AudioManager am = (android.media.AudioManager) getSystemService(Context.AUDIO_SERVICE);
            for (android.media.AudioDeviceInfo d : am.getDevices(android.media.AudioManager.GET_DEVICES_OUTPUTS)) {
                int t = d.getType();
                if (t == android.media.AudioDeviceInfo.TYPE_WIRED_HEADPHONES || t == android.media.AudioDeviceInfo.TYPE_WIRED_HEADSET
                        || t == android.media.AudioDeviceInfo.TYPE_USB_HEADSET) {
                    fone = "fio";
                    break;
                }
                if (t == android.media.AudioDeviceInfo.TYPE_BLUETOOTH_A2DP || t == android.media.AudioDeviceInfo.TYPE_BLUETOOTH_SCO
                        || (Build.VERSION.SDK_INT >= 31 && (t == android.media.AudioDeviceInfo.TYPE_BLE_HEADSET))) {
                    fone = "bluetooth";
                }
            }
            modo = am.getMode();
        } catch (Exception e) {
            Log.w("ClipBook", "infoAudio", e);
        }
        boolean ligacao = modo == android.media.AudioManager.MODE_IN_CALL || modo == android.media.AudioManager.MODE_IN_COMMUNICATION
                || modo == android.media.AudioManager.MODE_RINGTONE;
        return "fone=" + fone + ";ligacao=" + (ligacao ? "1" : "0");
    }

    /** Escolheram o idioma nas Configurações: no Android 13+, o celular fica sabendo (tag vazia = o do celular). */
    public void aplicarIdioma(String tag, String nada) {
        if (android.os.Build.VERSION.SDK_INT < 33) return;
        runOnUiThread(() -> {
            try {
                getSystemService(android.app.LocaleManager.class).setApplicationLocales(android.os.LocaleList.forLanguageTags(tag));
            } catch (Exception e) {
                Log.w("ClipBook", "aplicarIdioma", e);
            }
        });
    }

    /** A língua que está valendo dentro do app ("en" ou "pt"), para os avisos que o Android mostra. */
    private static volatile boolean ingles = false;

    public void definirLingua(String lingua, String nada) {
        ingles = lingua.equals("en");
    }

    private static String texto(String portugues, String emIngles) {
        return ingles ? emIngles : portugues;
    }

    /** Imagens PNG: cada uma vai para Imagens/ClipBook/<nome do projeto>. */
    private void salvarImagensDoZip(File origem) {
        String pasta = origem.getName().replaceAll("\\.zip$", "");
        int n = 0;
        Uri colecao = MediaStore.Images.Media.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY);
        try (java.util.zip.ZipInputStream zip = new java.util.zip.ZipInputStream(new java.io.FileInputStream(origem))) {
            java.util.zip.ZipEntry e;
            byte[] buf = new byte[64 * 1024];
            while ((e = zip.getNextEntry()) != null) {
                String nome = new File(e.getName()).getName();
                if (e.isDirectory() || !nome.endsWith(".png")) continue;
                ContentValues v = new ContentValues();
                v.put(MediaStore.MediaColumns.DISPLAY_NAME, nome);
                v.put(MediaStore.MediaColumns.MIME_TYPE, "image/png");
                v.put(MediaStore.MediaColumns.RELATIVE_PATH, Environment.DIRECTORY_PICTURES + "/ClipBook/" + pasta);
                v.put(MediaStore.MediaColumns.IS_PENDING, 1);
                Uri destino = getContentResolver().insert(colecao, v);
                if (destino == null) throw new java.io.IOException("sem destino");
                try (OutputStream out = getContentResolver().openOutputStream(destino)) {
                    if (out == null) throw new java.io.IOException("sem saída");
                    int k;
                    while ((k = zip.read(buf)) > 0) out.write(buf, 0, k);
                }
                v.clear();
                v.put(MediaStore.MediaColumns.IS_PENDING, 0);
                getContentResolver().update(destino, v, null, null);
                n++;
            }
        } catch (Exception ex) {
            Log.e("ClipBook", "Falha ao salvar as imagens", ex);
            Toast.makeText(this, texto("Não foi possível salvar na galeria", "Couldn't save to the gallery"), Toast.LENGTH_LONG).show();
            return;
        }
        Toast.makeText(this, n + (n == 1 ? texto(" imagem salva em Imagens/ClipBook/", " image saved to Pictures/ClipBook/") : texto(" imagens salvas em Imagens/ClipBook/", " images saved to Pictures/ClipBook/")) + pasta, Toast.LENGTH_LONG).show();
    }

    @Override
    protected void onActivityResult(int pedido, int resultado, Intent dados) {
        super.onActivityResult(pedido, resultado, dados);
        if (pedido == PEDIDO_AUDIO && resultado == RESULT_OK && dados != null && dados.getData() != null) {
            copiar(dados.getData());
        }
    }

    private void receber(Intent intent) {
        if (intent == null) return;
        Uri uri = null;
        if (Intent.ACTION_VIEW.equals(intent.getAction())) {
            uri = intent.getData();
        } else if (Intent.ACTION_SEND.equals(intent.getAction())) {
            uri = intent.getParcelableExtra(Intent.EXTRA_STREAM, Uri.class);
        }
        if (uri == null) return;
        copiar(uri);
        intent.setData(null);
    }

    /** Nome do arquivo como o usuário vê (ex.: "musica.mp3"), se o provedor disser. */
    private String nomeDe(Uri uri) {
        try (Cursor c = getContentResolver().query(uri, new String[]{OpenableColumns.DISPLAY_NAME}, null, null, null)) {
            if (c != null && c.moveToFirst()) return c.getString(0);
        } catch (Exception ignored) {
        }
        return null;
    }

    /** Copia para entrada/X.bin (e o nome original para X.nome). */
    private void copiar(Uri uri) {
        File pasta = new File(getFilesDir(), "clipbook/entrada");
        //noinspection ResultOfMethodCallIgnored
        pasta.mkdirs();
        String base = "entrada_" + System.currentTimeMillis();
        File tmp = new File(pasta, "recebendo.tmp");
        File destino = new File(pasta, base + ".bin");
        String nome = nomeDe(uri);
        if (nome != null) {
            try (OutputStream out = new FileOutputStream(new File(pasta, base + ".nome"))) {
                out.write(nome.getBytes(StandardCharsets.UTF_8));
            } catch (Exception ignored) {
            }
        }
        try (InputStream in = getContentResolver().openInputStream(uri);
             OutputStream out = new FileOutputStream(tmp)) {
            if (in == null) return;
            byte[] buf = new byte[64 * 1024];
            int n;
            while ((n = in.read(buf)) > 0) out.write(buf, 0, n);
        } catch (Exception e) {
            Log.e("ClipBook", "Não foi possível receber o arquivo", e);
            return;
        }
        //noinspection ResultOfMethodCallIgnored
        tmp.renameTo(destino);
    }
}
