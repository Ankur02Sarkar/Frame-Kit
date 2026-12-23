import { Hono } from "hono";

const app = new Hono<{ Bindings: Env }>();

app.get("/", (c) => c.text("Hello Hono!"));
app.get("/api/health", (c) =>
  c.json({ status: "ok", service: "framekit-api" }),
);

export default app;
