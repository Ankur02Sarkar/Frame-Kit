import { fetchReleases } from "~/lib/api";
import { apiOrigin } from "~/lib/server-env.server";
import { metaFor } from "~/lib/site";
import { ChangelogView } from "~/views/changelog-view";
import type { Route } from "./+types/changelog";

export const meta: Route.MetaFunction = () =>
  metaFor({
    title: "Changelog",
    description:
      "Framekit release notes and downloads, pulled from the latest GitHub releases.",
    path: "/changelog",
  });

export async function loader() {
  const origin = apiOrigin();
  const result = await fetchReleases(origin, 10);
  return { apiOrigin: origin, result };
}

export default function ChangelogRoute({ loaderData }: Route.ComponentProps) {
  return (
    <ChangelogView
      apiOrigin={loaderData.apiOrigin}
      result={loaderData.result}
    />
  );
}
