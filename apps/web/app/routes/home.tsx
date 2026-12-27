import { metaFor } from "~/lib/site";
import { HomeView } from "~/views/home-view";
import type { Route } from "./+types/home";

export const meta: Route.MetaFunction = () =>
  metaFor({
    title: "Framekit",
    description:
      "Framekit is a native desktop studio that connects your coding-agent harness to HyperFrames projects — preview, timeline, templates, local Kokoro voiceovers and export, all local-first.",
    path: "/",
  });

export default function HomeRoute() {
  return <HomeView />;
}
