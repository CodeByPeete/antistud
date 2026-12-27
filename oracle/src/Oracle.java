import java.io.BufferedReader;
import java.io.InputStreamReader;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.math.BigDecimal;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.HashMap;
import java.util.Map;
import java.util.Set;
import org.eclipse.swt.widgets.Display;
import org.eclipse.swt.widgets.MessageBox;
import org.nschmidt.ldparteditor.data.*;
import org.nschmidt.ldparteditor.enumtype.*;
import org.nschmidt.ldparteditor.helper.composite3d.*;
import org.nschmidt.ldparteditor.project.Project;
import org.nschmidt.ldparteditor.shell.editor3d.Editor3DWindow;
import org.nschmidt.ldparteditor.workbench.*;

/**
 * Runs tools of the original LDPartEditor without its window, so the new editor's results can be compared.
 *
 * Reads one job per line from standard input: {@code <input file> TAB <output file> TAB <tool> TAB <key>=<value> ...}
 * and answers each with {@code ok|failed TAB <milliseconds> TAB <messages the original would have shown>}.
 * The key {@code select} is {@code all} (default), {@code none} or line numbers such as {@code 3,7}.
 * Every other key is a setter of the tool's settings object, without "set", such as {@code af=5}.
 */
public final class Oracle {
    private interface Tool { void run(VertexManager v, Map<String, String> keys) throws Exception; }
    private static final Map<String, Tool> TOOLS = new HashMap<>();
    static {
        TOOLS.put("none", (v, k) -> { });
        TOOLS.put("edger2", (v, k) -> v.addEdges(fill(new Edger2Settings(), k)));
        TOOLS.put("unificator", (v, k) -> v.unificator(fill(new UnificatorSettings(), k)));
        TOOLS.put("rectifier", (v, k) -> v.rectify(fill(new RectifierSettings(), k), false, true));
        TOOLS.put("isecalc", (v, k) -> v.isecalc(fill(new IsecalcSettings(), k)));
        TOOLS.put("intersector", (v, k) -> v.intersector(fill(new IntersectorSettings(), k), false));
        TOOLS.put("meshreduce", (v, k) -> v.meshReduce(0, fill(new MeshReducerSettings(), k)));
        TOOLS.put("tjunction", (v, k) -> v.fixTjunctions(fill(new TJunctionSettings(), k)));
        TOOLS.put("catmull", (v, k) -> v.subdivideCatmullClark(false));
        TOOLS.put("loop", (v, k) -> v.subdivideLoop(false));
        TOOLS.put("translate", (v, k) -> v.transformSelection(View.ACCURATE_ID.translate(new BigDecimal[] {
            new BigDecimal(k.getOrDefault("x", "0")), new BigDecimal(k.getOrDefault("y", "0")), new BigDecimal(k.getOrDefault("z", "0"))}),
            null, Boolean.parseBoolean(k.getOrDefault("adjacent", "false")), false));
    }
    private static final Set<String> OWN_KEYS = Set.of("select", "x", "y", "z", "adjacent");

    /** The main window object without its widgets; the tools ask it for state but never draw. */
    static class Quiet extends Editor3DWindow {
        @Override public void updateTreeUnsavedEntries() { }
        @Override public void disableSelectionTab() { }
        @Override public void updateBgPictureTab() { }
        @Override public org.eclipse.swt.widgets.Shell getShell() { return null; }
    }

    private static <T> T fill(T settings, Map<String, String> keys) throws Exception {
        for (Map.Entry<String, String> e : keys.entrySet()) {
            if (OWN_KEYS.contains(e.getKey())) continue;
            Method setter = null;
            for (Method m : settings.getClass().getMethods())
                if (m.getName().equalsIgnoreCase("set" + e.getKey()) && m.getParameterCount() == 1) setter = m;
            if (setter == null) throw new IllegalArgumentException("no setting " + e.getKey());
            Class<?> t = setter.getParameterTypes()[0];
            String s = e.getValue();
            setter.invoke(settings, t == int.class ? (Object) Integer.valueOf(s) : t == boolean.class ? Boolean.valueOf(s)
                : t == double.class ? Double.valueOf(s) : t == BigDecimal.class ? new BigDecimal(s) : s);
        }
        return settings;
    }

    private static void start(String library) throws Exception {
        Field unsafeField = Class.forName("sun.misc.Unsafe").getDeclaredField("theUnsafe");
        unsafeField.setAccessible(true);
        Field window = Editor3DWindow.class.getDeclaredField("window");
        window.setAccessible(true);
        window.set(null, ((sun.misc.Unsafe) unsafeField.get(null)).allocateInstance(Quiet.class));
        Editor3DWindow.getAlive().set(true);
        UserSettingState s = new UserSettingState();
        s.setLdrawFolderPath(library);
        s.setUnofficialFolderPath(library + "/none");
        s.setAuthoringFolderPath(library + "/none");
        WorkbenchManager.setUserSettingState(s);
        Project.setProjectPath(library + "/none");
        LDConfig.loadConfig(library + "/LDConfig.ldr");
    }

    private static void select(DatFile d, String what) {
        VertexManager v = d.getVertexManager();
        if (what.equals("none")) return;
        if (what.equals("all")) { v.selectAll(new SelectorSettings(), true); return; }
        for (String n : what.split(",")) v.addTextLineToSelection(Integer.parseInt(n));
    }

    /** The tools run off the window thread while that thread keeps answering, as in the real program. */
    private static String runOffThread(Tool tool, VertexManager v, Map<String, String> keys) {
        Display display = Display.getDefault();
        String[] failure = {null};
        boolean[] done = {false};
        Thread t = new Thread(() -> {
            try { tool.run(v, keys); } catch (Throwable e) { failure[0] = e.toString(); e.printStackTrace(); }
            done[0] = true;
            display.wake();
        });
        t.start();
        while (!done[0]) if (!display.readAndDispatch()) display.sleep();
        while (display.readAndDispatch()) { }
        return failure[0];
    }

    public static void main(String[] args) throws Exception {
        start(args[0]);
        BufferedReader in = new BufferedReader(new InputStreamReader(System.in));
        for (String line; (line = in.readLine()) != null;) {
            if (line.isBlank()) continue;
            String[] job = line.split("\t");
            Map<String, String> keys = new HashMap<>();
            for (int i = 3; i < job.length; i++) keys.put(job[i].substring(0, job[i].indexOf('=')), job[i].substring(job[i].indexOf('=') + 1));
            Tool tool = TOOLS.get(job[2]);
            if (tool == null) { System.out.println("failed\t0\tunknown tool " + job[2]); continue; }
            MessageBox.SHOWN.clear();
            DatFile d = new DatFile(job[0], "", false, DatType.PART);
            d.parseForData(false);
            String failure = null;
            long t = System.nanoTime();
            try { select(d, keys.getOrDefault("select", "all")); failure = runOffThread(tool, d.getVertexManager(), keys); }
            catch (Exception e) { failure = e.toString(); }
            long ms = (System.nanoTime() - t) / 1_000_000;
            d.getVertexManager().setModifiedNoSync();
            Path out = Path.of(job[1]);
            if (out.getParent() != null) Files.createDirectories(out.getParent());
            Files.writeString(out, d.getText());
            // Otherwise the next job on this file would start from this one's result.
            Project.getUnsavedFiles().clear();
            Project.getParsedFiles().clear();
            Project.getOpenedFiles().clear();
            System.out.println((failure == null ? "ok" : "failed") + "\t" + ms + "\t" + (failure == null ? String.join(" | ", MessageBox.SHOWN) : failure).replaceAll("\\s+", " "));
            System.out.flush();
        }
        System.exit(0);
    }
}
