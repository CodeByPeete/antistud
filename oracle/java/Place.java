import java.math.BigDecimal;
import java.util.Map;
import org.nschmidt.ldparteditor.data.*;
import org.nschmidt.ldparteditor.enumtype.*;
import org.nschmidt.ldparteditor.helper.composite3d.*;

/** Tools that move, turn, stretch, round, colour and extrude what is selected. */
public final class Place implements Oracle.Group {
    @Override public void addTo(Map<String, Oracle.Tool> tools) {
        tools.put("set", (v, k) -> { v.selectObjectVertices(); transform(v, k, TransformationMode.SET, "0"); });
        tools.put("translate", (v, k) -> transform(v, k, TransformationMode.TRANSLATE, "0"));
        tools.put("rotate", (v, k) -> transform(v, k, TransformationMode.ROTATE, "0"));
        tools.put("scale", (v, k) -> transform(v, k, TransformationMode.SCALE, "1"));
        tools.put("swap", Place::swap);
        tools.put("round", (v, k) -> v.roundSelection(whole(k, "coordinates", 3), whole(k, "matrices", 5), yes(k, "adjacent"), true, on(k, "X"), on(k, "Y"), on(k, "Z")));
        tools.put("winding", (v, k) -> v.windingChangeSelection(true));
        tools.put("colour", (v, k) -> {
            int code = whole(k, "code", 16);
            GColour c = code < 0 ? new GColour(-1, .2f, .4f, .6f, 1f) : LDConfig.getColour(code);
            v.colourChangeSelection(code, c.getR(), c.getG(), c.getB(), c.getA(), true);
        });
        tools.put("ytruder", (v, k) -> v.yTruder(Oracle.fill(new YTruderSettings(), k)));
        tools.put("slant", (v, k) -> {
            // The lines that give the axes are kept as soon as something is noted for undo while they are selected.
            var data = new java.util.ArrayList<>(v.getSelectedLines());
            v.getSelectedLines().clear();
            for (String n : k.get("axes").split(",")) v.getSelectedLines().add((GData2) Oracle.file(v).getDrawPerLineNoClone().getValue(Integer.parseInt(n)));
            v.resetSlantingMatrixProjector();
            var store = Class.forName("org.nschmidt.ldparteditor.data.VM28SlantingMatrixProjector").getDeclaredMethod("storeAxisForSlantingMatrixProjector");
            store.setAccessible(true);
            store.invoke(v);
            v.getSelectedLines().clear();
            v.getSelectedLines().addAll(data);
            var settings = new SlantingMatrixProjectorSettings();
            settings.setMovingOriginToAxisCenter(!"false".equals(k.get("centre")));
            settings.setResettingSubfileTransformation(!"false".equals(k.get("reset")));
            v.projectWithSlantingMatrix(settings);
        });
    }

    private static BigDecimal number(Map<String, String> k, String key, String usual) { return new BigDecimal(k.getOrDefault(key, usual)); }
    private static int whole(Map<String, String> k, String key, int usual) { return Integer.parseInt(k.getOrDefault(key, "" + usual)); }
    private static boolean yes(Map<String, String> k, String key) { return "true".equals(k.get(key)); }
    /** Whether an axis takes part, usually yes. */
    private static boolean on(Map<String, String> k, String axis) { return k.getOrDefault("axes", "XYZ").contains(axis); }
    private static ManipulatorScope scope(Map<String, String> k) { return yes(k, "local") ? ManipulatorScope.LOCAL : ManipulatorScope.GLOBAL; }

    private static void transform(VertexManager v, Map<String, String> k, TransformationMode mode, String usual) {
        Vertex by = new Vertex(number(k, "x", usual), number(k, "y", usual), number(k, "z", usual));
        Vertex pivot = new Vertex(number(k, "px", "0"), number(k, "py", "0"), number(k, "pz", "0"));
        for (int i = 0; i < whole(k, "times", 1); i++) {
            if (yes(k, "copy")) { v.copy(); v.paste(null); }
            v.setXyzOrTranslateOrTransform(by, pivot, mode, on(k, "X"), on(k, "Y"), on(k, "Z"), yes(k, "adjacent") && !yes(k, "copy"), true, scope(k));
        }
    }

    private static void swap(VertexManager v, Map<String, String> k) throws Exception {
        v.selectObjectVertices();
        BigDecimal o = BigDecimal.ONE, n = BigDecimal.ZERO;
        Matrix m = switch (k.getOrDefault("pair", "XY")) {
            case "XY" -> new Matrix(n, o, n, n, o, n, n, n, n, n, o, n, n, n, n, o);
            case "XZ" -> new Matrix(n, n, o, n, n, o, n, n, o, n, n, n, n, n, n, o);
            default -> new Matrix(o, n, n, n, n, n, o, n, n, o, n, n, n, n, n, o);
        };
        if (yes(k, "local")) {
            var handle = Oracle.file(v).getLastSelectedComposite().getManipulator();
            Matrix turn = handle.getAccurateRotation();
            BigDecimal[] p = handle.getAccuratePosition();
            Matrix id = View.ACCURATE_ID;
            Matrix local = Matrix.mul(turn.invert().transpose(), id.translate(new BigDecimal[] {p[0].negate(), p[1].negate(), p[2].negate()}));
            local = Matrix.mul(turn.transpose(), Matrix.mul(m, local));
            m = Matrix.mul(id.translate(new BigDecimal[] {p[0], p[1], p[2]}), local);
        }
        if (yes(k, "copy")) { v.copy(); v.paste(null); }
        v.transformSelection(m, null, yes(k, "adjacent") && !yes(k, "copy"), true);
    }
}
