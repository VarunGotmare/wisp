// The 32px pixel pocket knife (design/installer.html). `rows` draws one rect
// per pixel run so the CSS can animate the rows (build-in, scan).
const KNIFE =
  "M4 2h1v1h-1zM4 3h2v1h-2zM20 3h9v1h-9zM4 4h3v1h-3zM20 4h9v1h-9zM4 5h4v1h-4zM20 5h9v1h-9zM4 6h5v1h-5zM20 6h9v1h-9zM4 7h6v1h-6zM23 7h4v1h-4zM4 8h7v1h-7zM23 8h4v1h-4zM4 9h2v1h-2zM7 9h4v1h-4zM23 9h4v1h-4zM5 10h1v1h-1zM7 10h5v1h-5zM22 10h4v1h-4zM5 11h2v1h-2zM8 11h4v1h-4zM22 11h4v1h-4zM5 12h2v1h-2zM8 12h4v1h-4zM22 12h4v1h-4zM6 13h2v1h-2zM9 13h4v1h-4zM21 13h4v1h-4zM6 14h2v1h-2zM9 14h4v1h-4zM21 14h4v1h-4zM6 15h7v1h-7zM21 15h4v1h-4zM7 16h6v1h-6zM20 16h4v1h-4zM7 17h6v1h-6zM20 17h4v1h-4zM7 18h7v1h-7zM20 18h4v1h-4zM8 19h6v1h-6zM19 19h4v1h-4zM5 20h22v1h-22zM3 21h26v1h-26zM2 22h28v1h-28zM2 23h4v1h-4zM9 23h21v1h-21zM2 24h4v1h-4zM9 24h5v1h-5zM26 24h4v1h-4zM2 25h4v1h-4zM9 25h5v1h-5zM26 25h4v1h-4zM2 26h28v1h-28zM2 27h28v1h-28zM3 28h26v1h-26zM5 29h22v1h-22z";
const RECTS = [...KNIFE.matchAll(/M(\d+) (\d+)h(\d+)/g)].map((m) => m.slice(1).map(Number));

export function Logo({ className, size, rows }: { className?: string; size: number; rows?: boolean }) {
  return (
    <svg className={className} width={size} height={size} viewBox="0 0 32 32" aria-hidden="true">
      {rows ? (
        RECTS.map(([x, y, w], i) => (
          <rect key={i} x={x} y={y} width={w} height={1} fill="currentColor" style={{ ["--r" as string]: y }} />
        ))
      ) : (
        <path fill="currentColor" d={KNIFE} />
      )}
    </svg>
  );
}

export function Mark({ className }: { className?: string }) {
  return (
    <svg className={className} viewBox="0 0 32 32" aria-hidden="true" shapeRendering="crispEdges">
      <path fill="currentColor" d={KNIFE} />
    </svg>
  );
}
