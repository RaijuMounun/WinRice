export default function ColorPaletteStrip({ colors }: { colors: string[] }) {
  return (
    <div className="flex -space-x-1 hover:space-x-1 transition-all duration-300">
      {colors.map((color, idx) => (
        <div
          key={idx}
          className="w-5 h-5 rounded-full border border-zinc-800 shadow-sm relative z-0 hover:z-10 hover:scale-110 transition-transform duration-200"
          style={{ backgroundColor: color }}
          title={color}
        />
      ))}
    </div>
  );
}
