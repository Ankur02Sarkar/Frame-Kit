import { metaFor } from "~/lib/site";
import { HomeView } from "~/views/home-view";
import type { Route } from "./+types/home";

export const meta: Route.MetaFunction = () =>
  metaFor({
    title: "Framekit",
    description:
      "Framekit is a desktop studio for making videos with your coding agent: preview, timeline, templates, local voiceovers and export on your Mac, PC or Linux workstation.",
    path: "/",
  });

export default function HomeRoute() {
  return <HomeView />;
}
