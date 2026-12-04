// An office file's content as markdown, for an agent's shell (docs/office-files.md): a workbook sheet by sheet and a
// deck slide by slide, each under its name, and any other document whole. Run as `bun read.ts <file>`; a file that
// does not read ends with its reason on the error stream and a nonzero status.

import { createRequire } from "node:module";

// The package is CommonJS marked as an ES module, and Bun's interop hands an ESM import its default export alone, so
// its named exports are read through require.
const office = createRequire(import.meta.url)("officeparser") as typeof import("officeparser");

type Part = import("officeparser").OfficeContentNode;

// What a part of the document is headed by: a sheet's name, a slide's number; none for any other part.
function title(part: Part): string | undefined {
  const metadata = part.metadata as { sheetName?: string; slideNumber?: number } | undefined;

  if (part.type === "sheet") {
    return metadata?.sheetName;
  }

  return part.type === "slide" && metadata?.slideNumber !== undefined ? `Slide ${metadata.slideNumber}` : undefined;
}

/** The file at `path` as markdown, sheets and slides each under a heading of its own. */
export async function markdown(path: string): Promise<string> {
  // Nothing is fetched from a network: a PDF's worker and its decoders are read from the installed package.
  const document = await office.OfficeParser.parseOffice(path, { allowRemoteAssets: false });
  const headed = document.content.some((part) => title(part) !== undefined);

  if (!headed) {
    return String((await document.to("md")).value);
  }

  const parts: string[] = [];

  for (const part of document.content) {
    const heading = title(part);
    const body = await office.OfficeGenerator.generate({ ...document, content: [part] }, "md");

    parts.push(heading === undefined ? String(body.value) : `## ${heading}\n\n${String(body.value)}`);
  }

  return parts.join("\n\n");
}

if (import.meta.main) {
  const [path] = process.argv.slice(2);

  if (path === undefined) {
    process.stderr.write("usage: bun read.ts <file>\n");
    process.exit(2);
  }

  try {
    process.stdout.write(`${await markdown(path)}\n`);
  } catch (error) {
    process.stderr.write(`${path}: ${error instanceof Error ? error.message : String(error)}\n`);
    process.exit(1);
  } finally {
    await office.terminateOcr();
  }
}
