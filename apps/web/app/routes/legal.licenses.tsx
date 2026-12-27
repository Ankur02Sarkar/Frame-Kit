import noticesData from "~/data/generated/notices.json";
import { metaFor } from "~/lib/site";
import { LicensesView } from "~/views/licenses-view";
import type { Route } from "./+types/legal.licenses";

export const meta: Route.MetaFunction = () =>
  metaFor({
    title: "Third-party licenses",
    description:
      "Third-party software, skills, fonts and components used by Framekit.",
    path: "/legal/licenses",
  });

export default function LicensesRoute() {
  return <LicensesView notices={noticesData} />;
}
