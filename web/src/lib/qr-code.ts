import encode from 'qr';

/** Light squares around the code, without which many cameras do not find it. */
const BORDER = 4;

/** Rows of squares, of which `true` is dark. Nothing if the contents are too long. */
export function squaresOf(contents: string): boolean[][] | undefined {
  // Less correction means larger squares, and a screen has no scratches.
  for (const ecc of ['medium', 'low'] as const) {
    try {
      return encode(contents, 'raw', { ecc, border: BORDER });
    } catch {
      // Then with less correction.
    }
  }
  return undefined;
}

/** Fills whole pixels with each square, or else its edges would be blurred. */
export function paint(canvas: HTMLCanvasElement, squares: boolean[][], widest: number): void {
  const size = Math.max(1, Math.floor(widest / squares.length));
  canvas.width = canvas.height = squares.length * size;
  const brush = canvas.getContext('2d');
  if (!brush) throw new Error('The browser cannot draw');
  brush.fillStyle = '#fff';
  brush.fillRect(0, 0, canvas.width, canvas.height);
  brush.fillStyle = '#000';
  squares.forEach((row, y) =>
    row.forEach((isDark, x) => {
      if (isDark) brush.fillRect(x * size, y * size, size, size);
    }),
  );
}
