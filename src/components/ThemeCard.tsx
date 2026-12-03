import ColorPaletteStrip from "./ColorPaletteStrip";

interface ThemeCardProps {
  name: string;
  author: string;
  image: string;
  colors: string[];
  active?: boolean;
  onApply?: () => void;
}

export default function ThemeCard({ name, author, image, colors, active, onApply }: ThemeCardProps) {
  return (
    <div className={`group rounded-2xl overflow-hidden bg-zinc-900/50 border transition-all duration-300 hover:shadow-2xl hover:shadow-violet-900/10 hover:-translate-y-1 ${
      active 
        ? 'border-violet-500/50 shadow-[0_0_20px_rgba(139,92,246,0.1)]' 
        : 'border-zinc-800/80 hover:border-zinc-700'
    }`}>
      <div className="relative aspect-[16/10] w-full overflow-hidden bg-zinc-950">
        {active && (
          <div className="absolute top-3 left-3 z-10 bg-violet-500 text-white text-[10px] font-bold px-2.5 py-1 rounded-full uppercase tracking-widest shadow-lg shadow-violet-500/30">
            Active
          </div>
        )}
        <img 
          src={image} 
          alt={name} 
          className="w-full h-full object-cover opacity-80 group-hover:opacity-100 transition-opacity duration-500 group-hover:scale-105"
        />
        <div className="absolute inset-0 bg-gradient-to-t from-zinc-950 via-transparent to-transparent opacity-60"></div>
      </div>
      
      <div className="p-5 flex flex-col space-y-4 relative">
        <div className="flex justify-between items-start">
          <div>
            <h3 className="font-semibold text-zinc-100 text-lg tracking-tight">{name}</h3>
            <p className="text-xs text-zinc-500 mt-0.5">by <span className="text-zinc-400">{author}</span></p>
          </div>
          <ColorPaletteStrip colors={colors} />
        </div>
        
        <div className="pt-2 flex space-x-3">
          <button className="flex-1 bg-zinc-800/80 hover:bg-zinc-700 text-zinc-300 text-xs font-semibold py-2.5 rounded-xl transition-colors">
            Preview
          </button>
          <button 
            onClick={onApply}
            className={`flex-1 text-xs font-semibold py-2.5 rounded-xl transition-all duration-200 ${
            active 
              ? 'bg-violet-500/10 text-violet-400 hover:bg-violet-500/20 border border-violet-500/20' 
              : 'bg-violet-600 hover:bg-violet-500 text-white shadow-lg shadow-violet-600/20'
          }`}>
            {active ? 'Applied' : 'Apply Theme'}
          </button>
        </div>
      </div>
    </div>
  );
}
