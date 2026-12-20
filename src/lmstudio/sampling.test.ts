import { describe, expect, it } from "vitest";
import type { AppSettings } from "../types";
import { commitCustomValue, commitSamplingMode, formatSampling, samplingMode } from "./sampling";

const base = { modelPrefs: {} } as unknown as AppSettings;

describe("샘플링 설정", () => {
  it("기본은 권장값(auto)이고 auto는 저장하지 않는다", () => {
    expect(samplingMode(undefined)).toBe("auto");
    const s = commitSamplingMode(base, "m", "server");
    expect(s.modelPrefs.m).toEqual({ sampling: "server" });
    const back = commitSamplingMode(s, "m", "auto");
    expect(back.modelPrefs.m).toBeUndefined();
  });

  it("직접 입력을 처음 고르면 권장값을 시작값으로 채운다", () => {
    const s = commitSamplingMode(base, "m", "custom", { temperature: 0.6, topP: 0.95, topK: 20 });
    expect(s.modelPrefs.m).toEqual({ sampling: "custom", customSampling: { temperature: 0.6, topP: 0.95, topK: 20 } });
    const again = commitSamplingMode(commitSamplingMode(s, "m", "server"), "m", "custom", { temperature: 1 });
    expect(again.modelPrefs.m.customSampling?.temperature).toBe(0.6);
  });

  it("직접 입력 칸은 범위 밖·빈 값을 비운다", () => {
    let s = commitSamplingMode(base, "m", "custom");
    s = commitCustomValue(s, "m", "temperature", "0.3");
    s = commitCustomValue(s, "m", "topP", "1.5");
    s = commitCustomValue(s, "m", "topK", "20.5");
    s = commitCustomValue(s, "m", "minP", "");
    expect(s.modelPrefs.m.customSampling).toEqual({ temperature: 0.3 });
  });

  it("다른 모델 설정(컨텍스트)은 그대로 둔다", () => {
    const withCtx = { modelPrefs: { m: { contextLength: 16384 } } } as unknown as AppSettings;
    const s = commitSamplingMode(commitSamplingMode(withCtx, "m", "server"), "m", "auto");
    expect(s.modelPrefs.m).toEqual({ contextLength: 16384 });
  });

  it("값 한 줄 표시", () => {
    expect(formatSampling({ temperature: 0.6, topP: 0.95, topK: 20, minP: 0 })).toBe(
      "temperature 0.6 · top_p 0.95 · top_k 20 · min_p 0",
    );
    expect(formatSampling({})).toBe("서버 기본값");
    expect(formatSampling(undefined)).toBe("서버 기본값");
  });
});
