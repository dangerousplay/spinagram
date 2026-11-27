const kpis = [
  { label: "Lead time (days)", value: "4.2", delta: "-18% vs last quarter", good: true },
  { label: "Deploys per week", value: "312", delta: "+24% vs last quarter", good: true },
  { label: "Change failure rate", value: "6.1%", delta: "+0.1 pt vs last quarter", good: false },
  { label: "Time to restore (min)", value: "38", delta: "-9% vs last quarter", good: true },
];

export default () => (
  <div className="w-[1920px] h-[1080px] bg-slate-50 p-24 flex flex-col gap-8 text-slate-900 font-sans">
    <h1 className="text-5xl font-bold">Key numbers</h1>
    <div className="grid grid-cols-4 gap-8 mt-16">
      {kpis.map((k) => (
        <div key={k.label} className="rounded-2xl border border-slate-200 bg-white p-9 shadow-sm flex flex-col gap-4">
          <div className="text-lg text-slate-500">{k.label}</div>
          <div className="text-6xl font-bold tracking-tight text-slate-900">{k.value}</div>
          <div className={k.good ? "text-emerald-600 font-semibold" : "text-red-600 font-semibold"}>{k.delta}</div>
        </div>
      ))}
    </div>
  </div>
);
