import type { Route } from "./+types/home";
import { Button } from "~/components/ui/button";
import {
  Card,
  CardContent,
  CardDescription,
  CardFooter,
  CardHeader,
  CardTitle,
} from "~/components/ui/card";

export function meta({}: Route.MetaArgs) {
  return [
    { title: "Framekit" },
    {
      name: "description",
      content: "React Router, Tailwind CSS, and Hono on Cloudflare Workers.",
    },
  ];
}

export default function Home() {
  return (
    <main className="flex min-h-svh items-center justify-center p-6">
      <Card className="w-full max-w-md">
        <CardHeader>
          <CardTitle className="text-2xl">Framekit</CardTitle>
          <CardDescription>
            React Router, Tailwind CSS v4, shadcn/ui, and Hono on Cloudflare
            Workers.
          </CardDescription>
        </CardHeader>
        <CardContent>
          <p className="text-muted-foreground">
            The web app runs on port 5173 and the API runs on port 8787. Replace
            this page in{" "}
            <code className="rounded bg-muted px-1.5 py-0.5 font-mono text-xs">
              app/routes/home.tsx
            </code>
          </p>
        </CardContent>
        <CardFooter className="gap-2">
          <Button>Get started</Button>
          <Button variant="outline">Documentation</Button>
        </CardFooter>
      </Card>
    </main>
  );
}
