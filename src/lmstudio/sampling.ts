import type { AppSettings, ModelPref, SamplingMode, SamplingValues } from "../types";

/** 샘플링 방식 선택지(결정 0020) */
export const SAMPLING_MODES: { value: SamplingMode; label: string }[] = [
  { value: "auto", label: "권장값 (자동)" },
  { value: "server", label: "서버 기본값" },
  { value: "custom", label: "직접 입력" },
];

export const SAMPLING_FIELDS: { key: keyof SamplingValues; label: string; step: string; min: number; max: number; integer?: boolean }[] = [
  { key: "temperature", label: "temperature", step: "0.05", min: 0, max: 2 },
  { key: "topP", label: "top_p", step: "0.05", min: 0.01, max: 1 },
  { key: "topK", label: "top_k", step: "1", min: 0, max: 1000, integer: true },
  { key: "minP", label: "min_p", step: "0.01", min: 0, max: 1 },
];

export function samplingMode(pref: ModelPref | undefined): SamplingMode {
  return pref?.sampling ?? "auto";
}

/** 모델별 설정을 바꾸고, 비면 그 모델 항목을 지운다. */
function updatePref(d: AppSettings, key: string, f: (cur: ModelPref) => ModelPref): AppSettings {
  const prefs = { ...d.modelPrefs };
  const next = f({ ...prefs[key] });
  for (const k of Object.keys(next) as (keyof ModelPref)[]) {
    if (next[k] === undefined) delete next[k];
  }
  if (Object.keys(next).length === 0) delete prefs[key];
  else prefs[key] = next;
  return { ...d, modelPrefs: prefs };
}

/** 방식을 고른다. 기본값(auto)은 저장하지 않는다. 직접 입력을 고르면 지금 권장값을 시작값으로 채운다. */
export function commitSamplingMode(
  d: AppSettings,
  key: string,
  mode: SamplingMode,
  startValues?: SamplingValues,
): AppSettings {
  return updatePref(d, key, (cur) => {
    if (mode === "auto") return { ...cur, sampling: undefined };
    if (mode === "custom" && !cur.customSampling && startValues) {
      return { ...cur, sampling: mode, customSampling: { ...startValues } };
    }
    return { ...cur, sampling: mode };
  });
}

/** 직접 입력 칸 하나를 반영한다. 빈 칸·숫자가 아닌 값·범위 밖 값은 비운다(서버 기본값). */
export function commitCustomValue(d: AppSettings, key: string, field: keyof SamplingValues, raw: string): AppSettings {
  const spec = SAMPLING_FIELDS.find((f) => f.key === field);
  const n = raw.trim() === "" ? NaN : Number(raw);
  const valid = spec !== undefined && Number.isFinite(n) && n >= spec.min && n <= spec.max && (!spec.integer || Number.isInteger(n));
  return updatePref(d, key, (cur) => {
    const values: SamplingValues = { ...cur.customSampling };
    if (valid) values[field] = n;
    else delete values[field];
    return { ...cur, customSampling: values };
  });
}

/** "temperature 0.6 · top_p 0.95 · top_k 20" 같은 한 줄. 빈 값은 빼고, 다 비면 "서버 기본값". */
export function formatSampling(v: SamplingValues | undefined): string {
  if (!v) return "서버 기본값";
  const parts = SAMPLING_FIELDS.filter((f) => v[f.key] !== undefined && v[f.key] !== null).map(
    (f) => `${f.label} ${v[f.key]}`,
  );
  return parts.length > 0 ? parts.join(" · ") : "서버 기본값";
}
