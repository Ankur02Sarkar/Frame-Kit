import { metaFor } from "~/lib/site";
import { DocsView } from "~/views/docs-view";
import type { Route } from "./+types/docs";

export const meta: Route.MetaFunction = () =>
  metaFor({
    title: "Documentation",
    description:
      "Framekit guide: install the app, connect your coding agent, install the video engine, use templates, edit the timeline, add music and voiceovers, preview live and export.",
    path: "/docs",
  });

export default function DocsRoute() {
  return <DocsView />;
}
