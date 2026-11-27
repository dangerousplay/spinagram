const kpis = [
  { label: "Lead time (days)", value: "4.2", delta: "-18% vs last quarter", good: true },
  { label: "Deploys per week", value: "312", delta: "+24% vs last quarter", good: true },
  { label: "Change failure rate", value: "6.1%", delta: "+0.1 pt vs last quarter", good: false },
  { label: "Time to restore (min)", value: "38", delta: "-9% vs last quarter", good: true },
];

export default () => (
  <div className="w-[1920px] h-[1080px] bg-slate-50 px-20 py-16 flex flex-col gap-8 text-slate-900 font-sans">
    <h1 className="text-5xl font-bold">Key numbers</h1>
    <div className="grid grid-cols-4 gap-6 mt-8">
      {kpis.map((k) => (
        <div key={k.label} className="rounded-2xl border border-slate-200 bg-white p-8 shadow-sm flex flex-col gap-4">
          <div className="text-lg text-slate-600">{k.label}</div>
          <div className="text-6xl font-bold tracking-tight text-slate-900">{k.value}</div>
          <div className={k.good ? "text-base text-emerald-700 font-semibold" : "text-base text-red-700 font-semibold"}>{k.delta}</div>
        </div>
      ))}
    </div>
    <div className="mt-auto rounded-2xl bg-slate-900 px-10 py-8 text-2xl text-slate-50">
      Smaller batches and faster reviews moved three of four measures in the right direction.
    </div>
  </div>
);
