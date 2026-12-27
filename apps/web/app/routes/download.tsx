import { fetchLatestRelease } from "~/lib/api";
import { detectPlatform } from "~/lib/platform";
import { apiOrigin } from "~/lib/server-env.server";
import { metaFor } from "~/lib/site";
import { DownloadView } from "~/views/download-view";
import type { Route } from "./+types/download";

export const meta: Route.MetaFunction = () =>
  metaFor({
    title: "Download",
    description:
      "Download Framekit for macOS, Windows or Linux. Real installers and checksums are served from the latest GitHub release.",
    path: "/download",
    image: "/media/app/workspace.png",
  });

export async function loader({ request }: Route.LoaderArgs) {
  const origin = apiOrigin();
  const result = await fetchLatestRelease(origin);
  const initialPlatform = detectPlatform({
    userAgent: request.headers.get("user-agent") ?? "",
  });
  return { apiOrigin: origin, result, initialPlatform };
}

export default function DownloadRoute({ loaderData }: Route.ComponentProps) {
  return (
    <DownloadView
      apiOrigin={loaderData.apiOrigin}
      result={loaderData.result}
      initialPlatform={loaderData.initialPlatform}
    />
  );
}
