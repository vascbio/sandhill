import java.io.BufferedOutputStream;
import java.io.DataOutputStream;
import java.io.PrintStream;
import java.nio.charset.StandardCharsets;
import java.util.Scanner;

import loci.common.DebugTools;
import loci.common.services.ServiceFactory;
import loci.formats.FormatTools;
import loci.formats.ImageReader;
import loci.formats.services.OMEXMLService;

/** Private worker bridge. Reads metadata and rectangular pixel windows from one file. */
public class BioFormatsWindow {
    private static void bytes(DataOutputStream out, byte[] value) throws Exception {
        out.writeInt(value.length);
        out.write(value);
        out.flush();
    }

    public static void main(String[] args) throws Exception {
        var out = new DataOutputStream(new BufferedOutputStream(System.out));
        System.setOut(new PrintStream(System.err, true, StandardCharsets.UTF_8));
        DebugTools.setRootLevel("OFF");
        var service = new ServiceFactory().getInstance(OMEXMLService.class);
        try (var reader = new ImageReader(); var input = new Scanner(System.in)) {
            var metadata = service.createOMEXMLMetadata();
            reader.setMetadataStore(metadata);
            reader.setFlattenedResolutions(false);
            reader.setId(args[0]);
            bytes(out, service.getOMEXML(metadata).getBytes(StandardCharsets.UTF_8));
            out.writeInt(reader.getSeriesCount());
            for (int i = 0; i < reader.getSeriesCount(); i++) {
                reader.setSeries(i);
                out.writeInt(reader.getSizeX());
                out.writeInt(reader.getSizeY());
                out.writeInt(reader.getEffectiveSizeC());
                out.writeInt(reader.getSizeZ());
                out.writeInt(reader.getSizeT());
                out.writeInt(reader.getRGBChannelCount());
                out.writeInt(reader.getBitsPerPixel());
                out.writeInt(reader.isLittleEndian() ? 1 : 0);
                out.writeInt(reader.isInterleaved() ? 1 : 0);
                bytes(out, FormatTools.getPixelTypeString(reader.getPixelType()).getBytes(StandardCharsets.UTF_8));
            }
            while (input.hasNextInt()) {
                reader.setSeries(input.nextInt());
                int c = input.nextInt(), z = input.nextInt();
                int x = input.nextInt(), y = input.nextInt(), w = input.nextInt(), h = input.nextInt();
                bytes(out, reader.openBytes(reader.getIndex(z, c, 0), x, y, w, h));
            }
        }
    }
}
