-- 0038_inference_projects_optional_dataset.sql
-- 允许先仅凭「项目名称 + 说明」创建独立 AI 解译项目，在发起解译时再绑定/选择目标影像数据集

ALTER TABLE cc_inference_projects
    ALTER COLUMN dataset_id DROP NOT NULL;
