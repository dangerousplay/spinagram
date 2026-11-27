const rows = [
  ["North", "3.8 d", "96", "5.2%"],
  ["South", "4.9 d", "71", "7.4%"],
  ["East", "4.1 d", "88", "6.0%"],
  ["West", "4.0 d", "57", "5.8%"],
];

export default () => (
  <div className="w-[1920px] h-[1080px] bg-slate-50 px-20 py-16 flex flex-col gap-8 text-slate-900 font-sans">
    <h1 className="text-5xl font-bold">Regions</h1>
    <table className="w-full border-collapse text-2xl mt-4">
      <thead>
        <tr className="border-b-2 border-slate-900 text-slate-600 font-semibold">
          <th className="px-6 py-5 text-left">Region</th>
          <th className="px-6 py-5 text-right">Lead time</th>
          <th className="px-6 py-5 text-right">Deploys</th>
          <th className="px-6 py-5 text-right">Failure rate</th>
        </tr>
      </thead>
      <tbody>
        {rows.map((r) => (
          <tr key={r[0]} className="border-b border-slate-200">
            <td className="px-6 py-5 text-left font-medium">{r[0]}</td>
            <td className="px-6 py-5 text-right tabular-nums">{r[1]}</td>
            <td className="px-6 py-5 text-right tabular-nums">{r[2]}</td>
            <td className="px-6 py-5 text-right tabular-nums">{r[3]}</td>
          </tr>
        ))}
      </tbody>
    </table>
    <p className="mt-auto text-base text-slate-600">Synthetic numbers for illustration. Lead time is the median over the quarter.</p>
  </div>
);
