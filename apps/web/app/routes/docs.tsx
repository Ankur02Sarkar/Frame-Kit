import { metaFor } from "~/lib/site";
import { DocsView } from "~/views/docs-view";
import type { Route } from "./+types/docs";

export const meta: Route.MetaFunction = () =>
  metaFor({
    title: "Documentation",
    description:
      "Framekit quickstart: connect an ACP agent harness, install the video engine, use templates and skills, generate local Kokoro voiceovers, edit the timeline and export.",
    path: "/docs",
  });

export default function DocsRoute() {
  return <DocsView />;
}
