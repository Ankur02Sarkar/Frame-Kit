import type { TemplateSummary } from "~/components/site/template-card";
import templatesData from "~/data/generated/templates.json";
import { metaFor } from "~/lib/site";
import { TemplatesView } from "~/views/templates-view";
import type { Route } from "./+types/templates";

export const meta: Route.MetaFunction = () =>
  metaFor({
    title: "Templates",
    description:
      "Browse Framekit's four video templates — Launch Promo, Social Reel, Kinetic Title and List Explainer — with previews and forms for your content.",
    path: "/templates",
  });

export default function TemplatesRoute() {
  return (
    <TemplatesView templates={templatesData.templates as TemplateSummary[]} />
  );
}
