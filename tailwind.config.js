/** @type {import('tailwindcss').Config} */
export default {
  content: [
    "./index.html",
    "./src/**/*.{js,ts,jsx,tsx}",
  ],
  theme: {
    extend: {
      colors: {
        // Hybrid/Pro UI vision (slate/zinc colors, violet accents)
        slate: {
          850: '#151c28',
          900: '#0f172a',
          950: '#020617',
        },
        zinc: {
          850: '#27272a',
          900: '#18181b',
          950: '#09090b',
        },
        violet: {
          500: '#8b5cf6',
          600: '#7c3aed',
        },
      }
    },
  },
  plugins: [],
}
