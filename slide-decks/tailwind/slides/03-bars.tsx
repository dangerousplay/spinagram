const bars = [
  { q: "Q1", h: "h-32", v: 200 },
  { q: "Q2", h: "h-44", v: 240 },
  { q: "Q3", h: "h-56", v: 280 },
  { q: "Q4", h: "h-72", v: 330 },
  { q: "Q5", h: "h-80", v: 420, hi: true },
];

export default () => (
  <div className="w-[1920px] h-[1080px] bg-slate-50 p-24 flex flex-col gap-8 text-slate-900 font-sans">
    <h1 className="text-5xl font-bold">Deploys per week</h1>
    <p className="text-2xl text-slate-600">Quarter 5 is the highest on record.</p>
    <div className="mt-16 flex items-end gap-6 h-96 border-b-2 border-slate-900 px-8">
      {bars.map((b) => (
        <div key={b.q} className="flex flex-col items-center gap-2">
          <div className="text-lg font-semibold">{b.v}</div>
          <div className={`w-28 rounded-t-lg ${b.h} ${b.hi ? "bg-amber-500" : "bg-blue-600"}`} />
        </div>
      ))}
    </div>
    <div className="flex gap-6 px-8 text-lg text-slate-500">
      {bars.map((b) => (
        <div key={b.q} className="w-28 text-center">{b.q}</div>
      ))}
    </div>
  </div>
);
