const bars = [
  { q: "Q1", h: "h-20", v: 200 },
  { q: "Q2", h: "h-28", v: 240 },
  { q: "Q3", h: "h-36", v: 280 },
  { q: "Q4", h: "h-44", v: 330 },
  { q: "Q5", h: "h-52", v: 420, hi: true },
];

export default () => (
  <div className="w-[1920px] h-[1080px] bg-slate-50 px-20 py-16 flex flex-col gap-8 text-slate-900 font-sans">
    <h1 className="text-5xl font-bold">Deploys per week</h1>
    <p className="text-2xl text-slate-600">Quarter 5 is the highest on record.</p>
    <div className="mt-12 flex items-end gap-12 h-80 border-b-2 border-slate-900 px-12">
      {bars.map((b) => (
        <div key={b.q} className="flex flex-col items-center gap-3">
          <div className="text-xl font-semibold">{b.v}</div>
          <div className={`w-32 rounded-t-lg ${b.h} ${b.hi ? "bg-amber-600" : "bg-blue-600"}`} />
        </div>
      ))}
    </div>
    <div className="flex gap-12 px-12 text-lg text-slate-600">
      {bars.map((b) => (
        <div key={b.q} className="w-32 text-center">{b.q}</div>
      ))}
    </div>
  </div>
);
