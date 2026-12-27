import { index, type RouteConfig, route } from "@react-router/dev/routes";

export default [
  index("routes/home.tsx"),
  route("download", "routes/download.tsx"),
  route("docs", "routes/docs.tsx"),
  route("templates", "routes/templates.tsx"),
  route("changelog", "routes/changelog.tsx"),
  route("legal/licenses", "routes/legal.licenses.tsx"),
] satisfies RouteConfig;
