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
import java.util.TreeSet;
import org.eclipse.swt.widgets.Display;
import org.eclipse.swt.widgets.Event;
import org.eclipse.swt.widgets.MessageBox;
import org.lwjgl.util.vector.Matrix4f;
import org.lwjgl.util.vector.Vector4f;
import org.nschmidt.ldparteditor.composite.Pointed;
import org.nschmidt.ldparteditor.data.*;
import org.nschmidt.ldparteditor.enumtype.*;
import org.nschmidt.ldparteditor.helper.composite3d.*;
import org.nschmidt.ldparteditor.project.Project;
import org.nschmidt.ldparteditor.shell.editor3d.Editor3DWindow;
import org.nschmidt.ldparteditor.shell.editor3d.toolitem.*;
import org.nschmidt.ldparteditor.state.KeyStateManager;
import org.nschmidt.ldparteditor.workbench.*;

/**
 * Runs tools of the original LDPartEditor without its window, so the new editor's results can be compared.
 *
 * Reads one job per line from standard input: {@code <input file> TAB <output file> TAB <tool> TAB <key>=<value> ...}
 * and answers each with {@code ok|failed TAB <milliseconds> TAB <messages the original would have shown>}.
 * The key {@code select} is {@code all} (default), {@code none} or line numbers such as {@code 3,7}.
 * Every other key is a setter of the tool's settings object, without "set", such as {@code af=5}.
 *
 * Tools named {@code select-...} start with nothing selected and answer with what is selected afterwards, one thing per
 * line: {@code line N} for a line of the file, {@code inside N K} for shape K (from 0) of the file in line N, and
 * {@code point X Y Z}. There, {@code select} also takes {@code N#K} and {@code points} takes {@code x y z;x y z};
 * {@code hide} hides lines with their points before.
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

    private static final Map<String, Tool> SELECTORS = new HashMap<>();
    static {
        SELECTORS.put("select-none", (v, k) -> v.clearSelection());
        SELECTORS.put("select-all", (v, k) -> v.selectAll(fill(new SelectorSettings(), k), true));
        SELECTORS.put("select-shown", (v, k) -> v.selectAll(fill(new SelectorSettings(), k), false));
        SELECTORS.put("select-inverse", (v, k) -> v.selectInverse(fill(new SelectorSettings(), k)));
        SELECTORS.put("select-colours", (v, k) -> v.selectAllWithSameColours(fill(new SelectorSettings(), k), true));
        SELECTORS.put("select-shown-colours", (v, k) -> v.selectAllWithSameColours(fill(new SelectorSettings(), k), false));
        SELECTORS.put("select-grown", (v, k) -> v.selectorSilent(fill(new SelectorSettings(), k)));
        SELECTORS.put("select-isolated", (v, k) -> v.selectIsolatedVertices());
        SELECTORS.put("select-point", (v, k) -> {
            Vertex p = new Vertex(new BigDecimal(k.getOrDefault("x", "0")), new BigDecimal(k.getOrDefault("y", "0")), new BigDecimal(k.getOrDefault("z", "0")));
            if (v.getVertices().contains(p)) v.getSelectedVertices().add(p);
        });
        SELECTORS.put("select-pick", Oracle::pick);
        // What is hidden after hiding, and after hiding and showing something again.
        SELECTORS.put("select-hidden", (v, k) -> report(v, k, v::hideSelection));
        SELECTORS.put("select-showed", (v, k) -> report(v, k, v::showSelection));
        SELECTORS.put("select-showed-all", (v, k) -> report(v, k, v::showAll));
    }

    /** Selects all that is hidden after a step. */
    private static void report(VertexManager v, Map<String, String> keys, Runnable step) throws Exception {
        step.run();
        SelectorSettings hidden = fill(new SelectorSettings(), keys);
        hidden.setHidden(true);
        v.selectorSilent(hidden);
        v.getSelectedVertices().addAll(v.getHiddenVertices());
    }

    private static <T> T blank(Class<T> type) throws Exception {
        Field f = sun.misc.Unsafe.class.getDeclaredField("theUnsafe");
        f.setAccessible(true);
        return type.cast(((sun.misc.Unsafe) f.get(null)).allocateInstance(type));
    }

    private static void set(Class<?> type, Object of, String name, Object value) throws Exception {
        Field f = type.getDeclaredField(name);
        f.setAccessible(true);
        f.set(of, value);
    }

    /** Answers where the pointer was let go. */
    static class Released extends PerspectiveCalculator {
        Vector4f at;
        Released() { super(null); }
        @Override public Vector4f get3DCoordinatesFromScreen(int x, int y) { return new Vector4f(at); }
    }

    /**
     * A click or a rectangle: {@code view=YAW,PITCH}, {@code from=RIGHT,DOWN} and {@code to=RIGHT,DOWN} in units from
     * the origin, {@code aim}, {@code ctrl}, {@code alt}, {@code through}, {@code controls}, {@code adjacent}.
     */
    private static void pick(VertexManager v, Map<String, String> k) throws Exception {
        double[] view = numbers(k.getOrDefault("view", "0,0")), from = numbers(k.get("from")), to = numbers(k.getOrDefault("to", k.get("from")));
        double y = Math.toRadians(view[0]), p = Math.toRadians(view[1]);
        double sy = Math.sin(y), cy = Math.cos(y), sp = Math.sin(p), cp = Math.cos(p);
        double[] right = {cy, 0, -sy}, down = {-sy * sp, cp, -cy * sp}, near = {-sy * cp, -sp, -cy * cp};
        Pointed c = blank(Pointed.class);
        c.keys = blank(KeyStateManager.class);
        set(KeyStateManager.class, c.keys, "ctrlPressed", "true".equals(k.get("ctrl")));
        set(KeyStateManager.class, c.keys, "altPressed", "true".equals(k.get("alt")));
        c.start = sum(right, from[0], down, from[1], near, 10000);
        c.width = sum(right, to[0] - from[0], down, 0, near, 0);
        c.height = sum(right, 0, down, to[1] - from[1], near, 0);
        c.turn = new Matrix4f();
        double[][] rows = {right, {-down[0], -down[1], -down[2]}, near};
        c.turn.m00 = (float) rows[0][0]; c.turn.m10 = (float) rows[0][1]; c.turn.m20 = (float) rows[0][2];
        c.turn.m01 = (float) rows[1][0]; c.turn.m11 = (float) rows[1][1]; c.turn.m21 = (float) rows[1][2];
        c.turn.m02 = (float) rows[2][0]; c.turn.m12 = (float) rows[2][1]; c.turn.m22 = (float) rows[2][2];
        // It takes what is nearer than 1/100 unit.
        c.zoom = .01f;
        c.through = "true".equals(k.get("through"));
        c.controls = "true".equals(k.get("controls"));
        Released released = blank(Released.class);
        released.at = sum(right, to[0], down, to[1], near, 10000);
        c.released = released;
        String aim = k.getOrDefault("aim", "points");
        set(MiscToggleToolItem.class, null, "movingAdjacentData", "true".equals(k.get("adjacent")));
        set(WorkingTypeToolItem.class, null, "workingType", aim.equals("points") ? ObjectMode.VERTICES : aim.equals("edges") ? ObjectMode.LINES : aim.equals("faces") ? ObjectMode.FACES : ObjectMode.SUBFILES);
        SelectorSettings kinds = fill(new SelectorSettings(), k);
        switch (aim) {
            case "points" -> v.selectVertices(c, false, false);
            case "edges" -> v.selectLines(c, kinds);
            case "faces" -> v.selectFaces(c, new Event(), kinds);
            default -> v.selectSubfiles(c, new Event());
        }
    }

    private static double[] numbers(String text) {
        return java.util.Arrays.stream(text.split(",")).mapToDouble(Double::parseDouble).toArray();
    }

    /** In thousandths of a unit, as the original counts. */
    private static Vector4f sum(double[] a, double x, double[] b, double y, double[] c, double z) {
        double[] r = new double[3];
        for (int i = 0; i < 3; i++) r[i] = (a[i] * x + b[i] * y + c[i] * z) * 1000;
        return new Vector4f((float) r[0], (float) r[1], (float) r[2], 1f);
    }

    /** Names everything that can be selected: lines by their number, shapes in files also by their place there. */
    private static Map<GData, String> names(DatFile d) throws Exception {
        Map<GData, String> names = new HashMap<>();
        for (int n = 1; d.getDrawPerLineNoClone().containsKey(n); n++) {
            GData g = d.getDrawPerLineNoClone().getValue(n);
            if (g.type() > 0 && g.type() < 6) names.put(g, "line " + n);
            if (g.type() == 1) inside((GData1) g, "inside " + n + " ", names, new int[1]);
        }
        return names;
    }

    private static void inside(GData1 file, String start, Map<GData, String> names, int[] count) throws Exception {
        Field f = GData1.class.getDeclaredField("myGData");
        f.setAccessible(true);
        for (GData g = (GData) f.get(file); g != null; g = g.getNext()) {
            if (g.type() == 1) inside((GData1) g, start, names, count);
            boolean measures = g instanceof GData2 l && !l.isLine || g instanceof GData3 t && !t.isTriangle;
            if (g.type() > 1 && g.type() < 6 && !measures) names.put(g, start + count[0]);
            if (g.type() > 1 && g.type() < 6 && !measures || g.type() == 0 && g.toString().startsWith("0 !LPE VERTEX")) count[0]++;
        }
    }

    private static void prepare(DatFile d, Map<String, String> keys) throws Exception {
        VertexManager v = d.getVertexManager();
        GDataCSG.clearSelection(d);
        if (keys.containsKey("hide")) {
            mark(d, keys.get("hide"));
            for (GData g : Set.copyOf(v.getSelectedData()))
                for (VertexInfo i : v.getLineLinkedToVertices().getOrDefault(g, Set.of())) v.getSelectedVertices().add(i.getVertex());
            v.hideSelection();
        }
        mark(d, keys.getOrDefault("select", ""));
        for (String point : keys.getOrDefault("points", "").split(";")) if (!point.isBlank()) {
            String[] at = point.split(" ");
            v.getSelectedVertices().add(new Vertex(new BigDecimal(at[0]), new BigDecimal(at[1]), new BigDecimal(at[2])));
        }
    }

    private static void mark(DatFile d, String what) throws Exception {
        VertexManager v = d.getVertexManager();
        for (String n : what.split(",")) if (!n.isBlank()) {
            if (!n.contains("#")) {
                // Like a click: a file is selected with its points.
                if (d.getDrawPerLineNoClone().getValue(Integer.parseInt(n)) instanceof GData1 file) v.addSubfileToSelection(file);
                else v.addTextLineToSelection(Integer.parseInt(n));
                continue;
            }
            String name = "inside " + n.replace('#', ' ');
            for (var e : names(d).entrySet()) if (e.getValue().equals(name)) {
                v.getSelectedData().add(e.getKey());
                switch (e.getKey()) {
                    case GData2 g -> v.getSelectedLines().add(g);
                    case GData3 g -> v.getSelectedTriangles().add(g);
                    case GData4 g -> v.getSelectedQuads().add(g);
                    case GData5 g -> v.getSelectedCondlines().add(g);
                    default -> { }
                }
            }
        }
    }

    private static String selected(DatFile d) throws Exception {
        VertexManager v = d.getVertexManager();
        Set<String> out = new TreeSet<>();
        Map<GData, String> names = names(d);
        for (GData g : v.getSelectedData()) if (names.containsKey(g)) out.add(names.get(g));
        for (Vertex p : v.getSelectedVertices()) out.add("point " + p.xp.toPlainString() + " " + p.yp.toPlainString() + " " + p.zp.toPlainString());
        return String.join("\n", out) + "\n";
    }

    /** Reports about a file instead of changing it. */
    private interface Report { String make(DatFile d) throws Exception; }
    private static final Map<String, Report> REPORTS = Map.of("flatten", Oracle::flatten, "problems", Oracle::problems);

    /** Every shape of the file and of all files in it, one per line, without anything else. */
    private static String flatten(DatFile d) throws Exception {
        Class<?> inliner = Class.forName("org.nschmidt.ldparteditor.helper.compositetext.Inliner");
        for (String flag : new String[] {"recursively", "noComment"}) {
            Field f = inliner.getDeclaredField(flag);
            f.setAccessible(true);
            f.setBoolean(null, true);
        }
        StringBuilder out = new StringBuilder();
        BFC facing = BFC.NOCERTIFY;
        boolean inverted = false;
        for (int n = 1; d.getDrawPerLineNoClone().containsKey(n); n++) {
            GData g = d.getDrawPerLineNoClone().getValue(n);
            if (g.type() == 6) {
                BFC t = ((GDataBFC) g).getType();
                if (t == BFC.INVERTNEXT) inverted = true;
                else facing = t == BFC.CCW ? BFC.CCW_CLIP : t == BFC.CW ? BFC.CW_CLIP : t;
                continue;
            }
            if (g.type() == 0 && g.toString().isBlank()) continue;
            BFC seen = !inverted ? facing : facing == BFC.CCW_CLIP ? BFC.CW_CLIP : facing == BFC.CW_CLIP ? BFC.CCW_CLIP : facing;
            inverted = false;
            String text = g.type() == 1 ? g.inlinedString(seen, LDConfig.getColour16()) : g.toString();
            for (String line : text.split("<br>")) if (line.matches("(0 !LPE VERTEX|[2-5]) .*")) out.append(line).append('\n');
        }
        return out.toString();
    }

    /** What the editor lists as problems: line, kind, code and message. */
    private static String problems(DatFile d) throws Exception {
        StringBuilder out = new StringBuilder();
        int n = 0;
        for (String line : Files.readAllLines(Path.of(d.getOldName()))) {
            n++;
            if (line.isBlank()) continue;
            var found = org.nschmidt.ldparteditor.text.DatParser.parseLine(line, n, 0, .5f, .5f, .5f, 1f, View.DUMMY_REFERENCE, View.ID, View.ACCURATE_ID, d, true, new java.util.HashSet<>());
            for (ParsingResult r : found)
                if (r.getMessage() != null) out.append(n).append('\t').append(r.getResultType()).append('\t').append(r.getType()).append('\t').append(r.getMessage()).append('\n');
        }
        return out.toString();
    }
    private static final Set<String> OWN_KEYS = Set.of("select", "x", "y", "z", "adjacent", "points", "hide", "view", "from", "to", "aim", "ctrl", "alt", "through", "controls");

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
            Tool selector = SELECTORS.get(job[2]);
            Tool tool = selector == null ? TOOLS.get(job[2]) : selector;
            Report report = REPORTS.get(job[2]);
            if (tool == null && report == null) { System.out.println("failed\t0\tunknown tool " + job[2]); continue; }
            MessageBox.SHOWN.clear();
            DatFile d = new DatFile(job[0], "", false, DatType.PART);
            d.parseForData(false);
            String failure = null;
            long t = System.nanoTime();
            String result = null;
            if (report != null) try { result = report.make(d); } catch (Exception e) { failure = e.toString(); }
            else try {
                if (selector == null) select(d, keys.getOrDefault("select", "all")); else prepare(d, keys);
                failure = runOffThread(tool, d.getVertexManager(), keys);
                if (selector != null && failure == null) result = selected(d);
            }
            catch (Exception e) { failure = e.toString(); }
            long ms = (System.nanoTime() - t) / 1_000_000;
            d.getVertexManager().setModifiedNoSync();
            Path out = Path.of(job[1]);
            if (out.getParent() != null) Files.createDirectories(out.getParent());
            Files.writeString(out, result == null ? d.getText() : result);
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
